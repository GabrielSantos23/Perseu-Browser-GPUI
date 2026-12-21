// The question and the page's text into an assistant's message box, left there for the person to read and send.
(() => {
  const text = __TEXT__;
  let looks = 0;
  const timer = setInterval(() => {
    const box = [...document.querySelectorAll('#prompt-textarea, .ql-editor[contenteditable="true"], [contenteditable="true"], textarea')]
      .find((el) => el.getClientRects().length > 0 && !el.readOnly && !el.disabled);
    if (!box) {
      if (++looks > 60) { clearInterval(timer); console.log('\u0001perseus-note:ask-failed'); }
      return;
    }
    clearInterval(timer);
    box.focus();
    document.execCommand('insertText', false, text);
    setTimeout(() => {
      const held = (box.value ?? box.innerText ?? '').replace(/\s+/g, '');
      console.log('\u0001perseus-note:' + (held.includes(text.slice(0, 40).replace(/\s+/g, '')) ? 'ask-ready' : 'ask-failed'));
    }, 300);
  }, 250);
})();
