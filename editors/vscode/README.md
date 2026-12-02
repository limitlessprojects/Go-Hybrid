# Hybrid syntax highlighting for VS Code

Open a Hybrid file, run **Change Language Mode**, and select **Hybrid (Go-Hybrid)**. To use this mode automatically in one project, add the following entry to that workspace's settings:

```json
{
  "files.associations": { "*.hy": "go-hybrid" }
}
```

For a workspace containing both Hybrid and Hy Lisp, narrow the association to the Hybrid source directory, for example `"**/hybrid-src/**/*.hy": "go-hybrid"`.

To try the extension directly from a repository checkout, run the following command from the repository root:

```sh
code --new-window --extensionDevelopmentPath="$PWD/editors/vscode" examples/01-hello/program.hy
```

In PowerShell, use:

```powershell
code --new-window --extensionDevelopmentPath="$($PWD.Path)\editors\vscode" examples/01-hello/program.hy
```

The grammar provides lexical highlighting and comment toggling. Hybrid's compiler remains responsible for checking syntax and types.

## Test

From `editors/vscode`, use Node.js and the two packages from VS Code's tokenization engine:

```sh
npm install --no-save --package-lock=false vscode-textmate@9.4.0 vscode-oniguruma@2.0.1
node test.cjs
```
