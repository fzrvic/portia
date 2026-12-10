# Vendored dbt packages

The dbt runner has no external network access. Approved packages are pinned in
the runner image and hydrated into each isolated model worktree before dbt runs.

The image-owned package bundle contains:

```text
dbt_packages/
  dbt_utils/
    dbt_project.yml
  audit_helper/
    dbt_project.yml
  ...
packages.yml
package-lock.yml
```

Only these package directory names are accepted: `dbt_utils`, `audit_helper`,
`codegen`, `dbt_external_tables`, `dbt_expectations`, and
`dbt_project_evaluator`.

`packages.yml` and dbt's generated `package-lock.yml` travel with the package
tree, so every run receives the same resolved versions. Image construction
fails when the approved package bundle cannot be resolved; model revisions
cannot add, replace, or fetch packages.

The runner discards revision-supplied `dbt_project.yml`, macros, and YAML files
before execution. It writes its own project configuration and copies only the
image-owned package bundle, so package approval cannot be bypassed through a
model revision.
