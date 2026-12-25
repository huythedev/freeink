/* The form of report.html. The server is report-server/ in the main branch. */
(() => {
'use strict';
const form = document.getElementById('report'), status = form.querySelector('.report-status'), button = form.querySelector('button');
const TEXTS = {
  sending: ['Sending…', 'Đang gửi…'],
  204: ['Sent. Thank you!', 'Đã gửi. Cảm ơn bạn!'],
  400: ['Check the email address.', 'Hãy kiểm tra lại địa chỉ email.'],
  429: ['Too many reports. Try again in a minute.', 'Bạn gửi hơi nhiều. Hãy thử lại sau một phút.'],
  failed: ['Could not send it. Your text is still here: try again, or use GitHub.', 'Chưa gửi được. Nội dung vẫn còn ở đây: hãy thử lại, hoặc báo trên GitHub.'],
};
let state;
const show = () => { status.textContent = state ? TEXTS[state][Number(document.documentElement.lang === 'vi')] : ''; };
const tell = next => { state = next in TEXTS ? next : 'failed'; show(); };
document.addEventListener('languagechange', show);
form.addEventListener('submit', async event => {
  event.preventDefault();
  button.disabled = true;
  tell('sending');
  try {
    const answer = await fetch('api/report', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ source: 'website', ...Object.fromEntries(new FormData(form)) }),
    });
    if (answer.status === 204) form.reset();
    tell(answer.status);
  } catch { tell('failed'); }
  button.disabled = false;
});
})();
