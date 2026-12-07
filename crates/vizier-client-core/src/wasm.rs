use wasm_bindgen::prelude::*;

use serde::Serialize;

use crate::{ClientKernel, KernelError, UiIntent};

#[derive(Debug)]
enum WasmBoundaryError {
    Kernel(KernelError),
    IntentDecode(serde_json::Error),
    OutputEncode(serde_json::Error),
}

impl WasmBoundaryError {
    const fn code(&self) -> &'static str {
        match self {
            Self::Kernel(error) => error.code(),
            Self::IntentDecode(_) => "intent_decode",
            Self::OutputEncode(_) => "output_encode",
        }
    }
}

impl std::fmt::Display for WasmBoundaryError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.code())
    }
}

impl std::error::Error for WasmBoundaryError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Kernel(error) => Some(error),
            Self::IntentDecode(error) | Self::OutputEncode(error) => Some(error),
        }
    }
}

fn js_error(error: WasmBoundaryError) -> JsValue {
    let code = error.code();
    drop(error);
    JsValue::from_str(code)
}

fn encode_output(value: &impl Serialize) -> Result<String, WasmBoundaryError> {
    serde_json::to_string(value).map_err(WasmBoundaryError::OutputEncode)
}

#[wasm_bindgen]
pub struct WasmClientKernel {
    inner: ClientKernel,
}

#[wasm_bindgen]
impl WasmClientKernel {
    /// Binds a recipient action to one accepted view and issues an ordinary
    /// public command or prompt response. No private command port is exposed.
    ///
    /// # Errors
    /// Rejects stale deliveries and invalid, unoffered or search-only actions.
    pub fn apply_recipient_action(
        &mut self,
        delivery: &str,
        bytes: &[u8],
    ) -> Result<String, JsValue> {
        let delivery = delivery
            .parse::<u64>()
            .ok()
            .filter(|d| *d != 0 && d.to_string() == delivery)
            .ok_or(KernelError::InvalidRecipientAction)
            .map_err(WasmBoundaryError::Kernel)
            .map_err(js_error)?;
        let output = self
            .inner
            .apply_recipient_action(delivery, bytes)
            .map_err(WasmBoundaryError::Kernel)
            .map_err(js_error)?;
        encode_output(&output).map_err(js_error)
    }
    /// Opts into the staging single-view transport before start; hosts remain gated.
    ///
    /// # Errors
    /// Rejects a transport change after negotiation has started.
    pub fn enable_player_view(&mut self) -> Result<(), JsValue> {
        self.inner
            .enable_player_view()
            .map_err(WasmBoundaryError::Kernel)
            .map_err(js_error)
    }
    /// Feature probe for atomic PAY (6) with ordered offer IDs.
    #[must_use]
    #[expect(clippy::unused_self, reason = "Retain the browser instance-method ABI")]
    pub fn supports_whole_payment(&self) -> bool {
        true
    }

    /// Feature probe before an adapter sends a receipt-awaited command.
    #[must_use]
    #[expect(clippy::unused_self, reason = "Retain the browser instance-method ABI")]
    pub fn supports_command_receipts(&self) -> bool {
        true
    }
    /// Creates one browser client kernel.
    ///
    /// # Errors
    ///
    /// Returns a JavaScript error for an invalid identity.
    #[wasm_bindgen(constructor)]
    pub fn new(
        match_id: &[u8],
        connection_id: &[u8],
        command_nonce: &[u8],
    ) -> Result<WasmClientKernel, JsValue> {
        ClientKernel::new_browser(match_id, connection_id, command_nonce)
            .map(|inner| Self { inner })
            .map_err(WasmBoundaryError::Kernel)
            .map_err(js_error)
    }

    /// Restores one versioned persisted browser protocol session.
    ///
    /// # Errors
    ///
    /// Returns a JavaScript error when the checkpoint is malformed or belongs
    /// to a different match or connection.
    pub fn restore(
        match_id: &[u8],
        connection_id: &[u8],
        checkpoint_json: &str,
        command_nonce: &[u8],
    ) -> Result<WasmClientKernel, JsValue> {
        ClientKernel::restore_browser(match_id, connection_id, checkpoint_json, command_nonce)
            .map(|inner| Self { inner })
            .map_err(WasmBoundaryError::Kernel)
            .map_err(js_error)
    }

    /// Returns the current versioned protocol-session checkpoint.
    ///
    /// # Errors
    ///
    /// Returns a JavaScript error if checkpoint serialization fails.
    pub fn checkpoint_json(&self) -> Result<String, JsValue> {
        self.inner
            .checkpoint_json()
            .map_err(WasmBoundaryError::Kernel)
            .map_err(js_error)
    }

    /// Starts negotiation and returns one JSON effect batch.
    ///
    /// # Errors
    ///
    /// Returns a JavaScript error when effect serialization fails.
    pub fn start(&mut self) -> Result<String, JsValue> {
        let output = self
            .inner
            .start()
            .map_err(WasmBoundaryError::Kernel)
            .map_err(js_error)?;
        encode_output(&output).map_err(js_error)
    }

    /// Starts negotiation with one opaque Game admission capability.
    ///
    /// # Errors
    ///
    /// Returns a JavaScript error for an invalid capability or when effect
    /// serialization fails.
    pub fn start_with_admission(&mut self, capability: &[u8]) -> Result<String, JsValue> {
        let output = self
            .inner
            .start_with_admission(capability)
            .map_err(WasmBoundaryError::Kernel)
            .map_err(js_error)?;
        encode_output(&output).map_err(js_error)
    }

    /// Applies one binary server frame and returns one JSON effect batch.
    ///
    /// # Errors
    ///
    /// Returns a JavaScript error for invalid protocol input or serialization.
    pub fn ingest_server_frame(&mut self, bytes: &[u8]) -> Result<String, JsValue> {
        let output = self
            .inner
            .ingest_server_frame(bytes)
            .map_err(WasmBoundaryError::Kernel)
            .map_err(js_error)?;
        encode_output(&output).map_err(js_error)
    }

    /// Installs scoped worker text in the kernel's common render model.
    ///
    /// # Errors
    /// Rejects stale, malformed or unbound presentation without changing state.
    pub fn apply_player_view_text(
        &mut self,
        delivery: &str,
        root_epoch: &str,
        bytes: &[u8],
    ) -> Result<String, JsValue> {
        let output = self
            .inner
            .apply_player_view_text(delivery, root_epoch, bytes)
            .map_err(WasmBoundaryError::Kernel)
            .map_err(js_error)?;
        encode_output(&output).map_err(js_error)
    }

    /// Applies one JSON UI intention and returns one JSON effect batch.
    ///
    /// # Errors
    ///
    /// Returns a JavaScript error for malformed JSON, a stale interaction, or
    /// effect serialization failure.
    pub fn apply_intent(&mut self, json: &str) -> Result<String, JsValue> {
        let intent = serde_json::from_str::<UiIntent>(json)
            .map_err(WasmBoundaryError::IntentDecode)
            .map_err(js_error)?;
        let output = self
            .inner
            .apply_intent(intent)
            .map_err(WasmBoundaryError::Kernel)
            .map_err(js_error)?;
        encode_output(&output).map_err(js_error)
    }

    /// Notifies the kernel that the socket closed.
    ///
    /// # Errors
    ///
    /// Returns a JavaScript error when effect serialization fails.
    pub fn transport_closed(&mut self) -> Result<String, JsValue> {
        encode_output(&self.inner.transport_closed()).map_err(js_error)
    }
}

/// Stateless local-editor display; never loads a snapshot into a client session.
///
/// # Errors
/// Rejects invalid or actionable snapshots and failed output serialization.
#[cfg(feature = "authoring")]
#[wasm_bindgen]
pub fn render_editor_snapshot(bytes: &[u8]) -> Result<String, JsValue> {
    let model = crate::render_editor_snapshot(bytes)
        .map_err(|error| JsValue::from_str(&error.to_string()))?;
    encode_output(&model).map_err(js_error)
}
