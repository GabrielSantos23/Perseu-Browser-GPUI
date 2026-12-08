// Perseus' page for the extension, kept hidden: it hands what the extension's worker says on the bridge to the shell
// (as console lines, which the shell takes from this page only) and the shell's answers back.
const channel = new BroadcastChannel('perseus-bridge');
channel.onmessage = ({ data }) => console.log('\u0001perseus-ext:' + JSON.stringify(data));
globalThis.perseusSend = (message) => channel.postMessage(message);
