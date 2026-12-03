# Bracton for VS Code

[Bracton](https://github.com/bmander/bracton) is a language for working out who owes whom what,
with the proof of it. Files end in `.brac`.

Colouring, which needs nothing else installed:

- Rules, tables, declarations, events and answers
- Strings, comments, dates, months and quarters, amounts, percentages, `:symbols`
- Variables, by the convention that they start with a capital
- Code fenced as `bracton` in Markdown, in the editor

With the language server, which the extension starts as `python3 -m bracton lsp` in the workspace
folder (`bracton.server.command` changes that):

- What is refused, and the warnings, as you type; for a case, each expectation not met
- Hover: what a predicate is declared as; a rule's gloss and where its text is published
- Go to definition, for predicates, rules named by `overrides`, and files named by `use`
- Each rule's label is a link to the law it encodes
- The outline, and completion of names

The server is part of the `bracton` Python package: `pip install git+https://github.com/bmander/bracton`.

## Install from this repository

```sh
cd editors/vscode
npm install
npx @vscode/vsce package
code --install-extension bracton-0.2.0.vsix
```

The grammar is `syntaxes/bracton.tmLanguage.json`, a TextMate grammar that other editors can use
as it is.
