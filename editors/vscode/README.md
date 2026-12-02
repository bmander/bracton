# Bracton for VS Code

Syntax highlighting for [Bracton](https://github.com/bmander/bracton), a language for working out
who owes whom what, with the proof of it. Files end in `.brac`.

- Rules, tables, declarations, events and answers
- Strings, comments, dates, months and quarters, amounts, percentages, `:symbols`
- Variables, by the convention that they start with a capital
- Code fenced as `bracton` in Markdown, in the editor

## Install from this repository

```sh
cd editors/vscode
npx @vscode/vsce package
code --install-extension bracton-0.1.0.vsix
```

The grammar is `syntaxes/bracton.tmLanguage.json`, a TextMate grammar that other editors can use
as it is.
