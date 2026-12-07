"""Validate one applied integration patch before its exact-tree review."""

import sys


def refresh(api, database, epoch, contexts, worktree, state_dir, build_id, prepared,
            repaired, stages, semantic_reviews, runner, log):
    from card_agent_reconciliation_patch import apply_patch
    maintenance = prepared["ticket"]["policy"] == "integration-maintenance-v2"
    if maintenance:
        from card_agent_integration_maintenance import apply_patch
    prefix = "maintenance-" if maintenance else "reconciliation-"

    def stage(name, command):
        return api.run_recorded_stage(database, build_id, stages, runner, command,
                                      worktree, log, prefix + name)

    if not prepared.get("resume_validation"):
        with api.build_step(database, build_id, "integration-maintenance" if maintenance else "reconciliation-patch"):
            result = apply_patch(database, epoch["id"], build_id, worktree)
            stages.append(result)
            api.persist_stage(database, build_id, len(stages) - 1, result)
    required = prepared["ticket"]["required_tests"]
    if maintenance and "web-tests" in required:
        # The engine has no web tests; the hosted service owns its browser tests.
        raise ValueError("maintenance names a web test stage this repository no longer has")
    rust = required
    if rust:
        stage("required-tests", (sys.executable, str(api.ROOT / "scripts/card_agent_evidence.py"),
                                "--repo", str(worktree), *rust))
    base = prepared["checkpoint"]["publication_base"]
    for context in contexts:
        stage("focused:" + context["candidate"]["id"],
              api.focused_command(context, state_dir, base, contexts, worktree, repaired))
    for name, command in (
        ("consolidation", api.consolidation_command()),
        ("publication", api.publication_command()),
        ("test-inventory", api.test_inventory_command(contexts, state_dir)),
    ):
        stage(name, command)
    if rust:
        stage("required-test-inventory", (sys.executable, str(api.ROOT / "scripts/card_agent_test_inventory.py"), "--tests", *rust))
    api.commit_changes(worktree, f"Refresh reconciled card integration {epoch['id']}")
    stage("test-budget-policy", (sys.executable, str(api.ROOT / "scripts/card_agent_test_budget.py")))
    stage("characterization", api.characterization_command(
        worktree, state_dir / (prefix + "characterization"), base,
        database=database, contexts=contexts, epoch_id=epoch["id"]))
    api.commit_changes(worktree, f"Retain reconciled card state hashes for {epoch['id']}")
    checkpoint = prepared["checkpoint"]
    api.checkpoints.retain(database, epoch, contexts, worktree, state_dir / "review-reconciliation", {
        "stages": stages, "semantic_reviews": semantic_reviews,
        "primary_tree": checkpoint["primary_tree"], "alternate_tree": checkpoint["alternate_tree"],
        "publication_base": base, "rebase_count": 1,
    })
