# Repository workflow

- Develop on a descriptive milestone or topic branch, never directly on the default branch. The default branch is currently `master`.
- Make small, coherent commits as each logical change becomes buildable and passes its relevant checks. Push progress to the feature branch regularly.
- When the user reports a new bug, check for an existing matching GitHub issue and create or update the issue with reproduction steps, expected behavior, actual behavior, and verification results. Reference its number in related commits and the fixing pull request.
- Use pull requests to integrate milestone work. A draft PR may be opened while work is in progress. Merge into the default branch only when the complete milestone scope and exit criteria are verified, the diff is reviewed, and any repository-required checks/reviews pass.
- Before a milestone merge, run `npm run check`, `npm run build`, and `cargo test --manifest-path src-tauri/Cargo.toml --lib` from `dashlet/`, plus the milestone's native/runtime checks. Record material limitations honestly in `PLAN.md`.
- Link resolved bugs with `Fixes #number` in the milestone PR targeting the default branch. Keep issues open while their fixes exist only on unfinished feature branches.
- Preserve published history. Do not force-push the default branch or rewrite shared commits without explicit authorization. Use a follow-up fix or revert for published mistakes.
- After a milestone PR is merged, remove the completed feature branch after confirming it has no unmerged work.

These rules follow the user's requested milestone gates and the primary guidance in [Git workflows](https://git-scm.com/docs/gitworkflows), [GitHub flow](https://docs.github.com/en/get-started/using-github/github-flow), and [linking issues to pull requests](https://docs.github.com/en/issues/tracking-your-work-with-issues/using-issues/linking-a-pull-request-to-an-issue).
