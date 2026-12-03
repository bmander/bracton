// Starts Bracton's language server for .brac files: `python3 -m bracton lsp`, or whatever
// bracton.server.command says, in the workspace folder. Colouring needs none of this.
const vscode = require('vscode');
const { LanguageClient } = require('vscode-languageclient/node');

let client;

async function start() {
  const config = vscode.workspace.getConfiguration('bracton');
  if (!config.get('server.enabled')) return;
  const [command, ...args] = config.get('server.command');
  client = new LanguageClient('bracton', 'Bracton', { command, args },
    { documentSelector: [{ scheme: 'file', language: 'bracton' }] });
  try {
    await client.start();
  } catch {
    client = undefined;
    vscode.window.showWarningMessage(
      `Bracton: the language server did not start (${command} ${args.join(' ')}). ` +
      'Files are still coloured. Install it with "pip install git+https://github.com/bmander/bracton", or set bracton.server.command.');
  }
}

async function stop() {
  const running = client;
  client = undefined;
  if (running) await running.stop();
}

async function restart() {
  await stop();
  await start();
}

function activate(context) {
  context.subscriptions.push(
    vscode.commands.registerCommand('bracton.restartServer', restart),
    vscode.workspace.onDidChangeConfiguration(e => e.affectsConfiguration('bracton.server') && restart()));
  return start();
}

module.exports = { activate, deactivate: stop };
