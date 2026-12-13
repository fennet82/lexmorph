# The README demo. Re-record from the repository root with:  vhs demo/demo.tape
# Needs vhs (https://github.com/charmbracelet/vhs), which needs ttyd and ffmpeg.

Output demo/demo.gif

Set Shell bash
Set FontSize 15
Set Width 1100
Set Height 860
Set Padding 20
Set Theme "Catppuccin Mocha"
Set TypingSpeed 45ms

# Build lexmorph, put it on PATH, and work on a throwaway copy of demo/project.
Hide
Type `export PATH="$(dirname "$(cargo build --release --quiet -p lexmorph --message-format=json-render-diagnostics | jq -r 'select(.executable != null) | .executable')"):$PATH"` Enter
Type `cd "$(mktemp -d)" && cp -r "$OLDPWD/demo/project/." . && export PS1='\[\e[1;34m\]$ \[\e[0m\]' && clear` Enter
Sleep 2s
Show

Type "# a small TypeScript project; rename the word bla to hello" Enter
Sleep 1s
Type "cat lexmorph.toml" Enter
Sleep 3s
Type "tail -n +1 src/bla/bla.ts src/main.ts" Enter
Sleep 5s

Type "clear" Enter
Type "lexmorph run        # preview: a diff and warnings, nothing written" Enter
Sleep 9s

Type "clear" Enter
Type "lexmorph run --write | tail -1" Enter
Sleep 2s
Type "tail -n +1 src/hello/hello.ts src/main.ts" Enter
Sleep 5s
Type "lexmorph lint     # no errors: only the library's blaHelper still says bla" Enter
Sleep 5s
