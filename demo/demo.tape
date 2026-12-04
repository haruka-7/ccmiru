# Capture du README avec VHS (https://github.com/charmbracelet/vhs).
# À lancer depuis la racine du dépôt, ccmiru installé (`cargo install --path .`) :
#     vhs demo/demo.tape
# Les sessions affichées sont inventées par demo/fixtures.py.

Output assets/demo.gif

Set Shell "bash"
Set FontSize 15
Set Width 1600
Set Height 590
Set Padding 16
Set Theme "Catppuccin Mocha"
Set TypingSpeed 60ms

Hide
Type "export CCMIRU_CLAUDE_DIR=/tmp/ccmiru-demo/.claude; python3 demo/fixtures.py $CCMIRU_CLAUDE_DIR --live 60 & alias ccmiru='ccmiru --no-oauth'; sleep 1; clear"
Enter
Sleep 1.5s
Show

Type "ccmiru"
Sleep 400ms
Enter
Sleep 4s
Screenshot assets/screenshot.png

Right
Sleep 1.5s
Enter
Sleep 3s
Down
Sleep 2.5s
Down
Sleep 2.5s
Escape
Sleep 1.5s
Down
Sleep 1.2s
Left
Sleep 1.2s
Up
Sleep 4s
Type "q"
Sleep 500ms
