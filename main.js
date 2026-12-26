/* FreeInk website — no analytics, external runtime libraries or accounts. */

/** The layers of the app window in the language of the page. */
function loadPlates() {
  document.querySelectorAll('[data-plate]').forEach(img => {
    const src = `assets/tour/${img.dataset.plate}-${document.documentElement.lang === 'vi' ? 'vi' : 'en'}.webp`;
    if (img.getAttribute('src') !== src) img.src = src;
  });
}

(()=>{'use strict';
const translations={
 en:{
  windowsWarning:'Does Windows show a blue warning the first time? Click More info, then Run anyway.',installHelp:'How to install, step by step →',navSupport:'Support',skip:'Skip to content',navFeatures:'Features',navDownload:'Get FreeInk',heroLine1:'Make room for',heroLine2:'every idea',heroDesc:'A free app for writing by hand on Windows and Mac. Write on your PDFs, leave space for answers, edit Word files. It works without internet.',downloadWin:'Download for Windows',otherDownloads:'Download for Mac',heroNote:'Free forever · No account needed · No ads',trust1Title:'Free',trust1Desc:'Nothing to pay, now or later.',trust2Title:'Works without internet',trust2Desc:'Your notes stay on your computer.',trust3Title:'Always sharp',trust3Desc:'Zoom in or print: your writing never blurs.',featuresTitle:"What can you do|with FreeInk?",featuresDesc:"Choose a feature to see where it is in the app and how to use it.",feat1Title:"Write and highlight",feat1Body:"Vary the line width with pen pressure. Move a diagram or copy it to another note with the lasso.",feat2Title:"Organize your pages",feat2Body:"Add a page, switch from ruled to graph paper or find a notebook by title.",feat3Title:"Make space in a PDF",feat3Body:'Press Enter after a question. The rest of the page moves down with your handwriting.',feat4Title:"Edit Word files",feat4Body:'Type and write by hand in a Word file. You can still edit it in Word.',feat5Title:'Keep your notes safe',feat5Body:'FreeInk makes a copy every day. Add a USB drive to keep a second one.',feat6Title:'Share and print',feat6Body:'Turn a note into a PDF or a picture to send. See every page before you print it.',previewAlt:'FreeInk with a physics note: ink, highlighter, shapes and text on ruled paper',downloadTitle:'Get FreeInk',downloadDesc:'Choose your computer. You do not need an account.',windowsDesc:'For Windows 10 and 11. Works with a mouse, a drawing tablet or a screen with a pen.',latest:'NEWEST VERSION',windowsExe:'Download for Windows',windowsPortable:'Use it without installing',macDesc:'For Macs with an Apple chip (M1 or newer).',macDmg:'Download for Mac',macWarning:'Drag FreeInk to Applications. Does the Mac block it the first time? Open System Settings → Privacy & Security and click Open Anyway.',allReleases:'All versions →',faqTitle:'Questions people ask.',faq1Q:'Is FreeInk really free?',faq1A:'Yes. There is nothing to pay and no account to make. FreeInk is open source: anybody can look at how it is made.',faq2Q:'Where are my notes saved?',faq2A:'On your computer, and FreeInk saves them by itself while you write. It also makes a copy every day. Notes do not move to your other computers by themselves; the user guide shows how to take them along.',faq3Q:'Does my writing get blurry in a PDF?',faq3A:'No. Your writing stays sharp however far you zoom in, and so does the text of the PDF. Only photos and scanned pages stay as sharp as they were.',faq4Q:'Can I open PDF and Word files?',faq4A:'Yes, just drag them into the FreeInk window. You can write on a PDF by hand, and in a Word file you can also change the text.',faq5Q:'Why does my computer warn me about FreeInk?',faq5A:'Windows and Mac warn about every app whose maker has not bought a certificate, and FreeInk has none yet. Only go on if you downloaded FreeInk from this page. The Support page shows what to click.',faq6Q:'How do I get new versions?',faq6A:'You do not have to do anything: FreeInk downloads a new version by itself and installs it when you close the app. Your notes stay.',moreQuestions:'Need more help?',readManual:'Go to Support',closingTitle:'Ready to|write?',closingDesc:'Download it, open it and write. That is all.',closingButton:'Get FreeInk for free',footerDesc:'A free app for writing by hand.',footerSource:'Source code',footerManual:'User guide',footerLicense:'MIT license',footerIndependent:'Independent open-source project.',macUnavailable:'Find Mac builds',macVersionUnavailable:'See releases',pageDescription:'Write by hand, make space in PDFs and edit Word files offline. FreeInk is a free, open-source notebook for Windows and Mac.'
 },
 vi:{
  windowsWarning:'Lần đầu mở, Windows hiện cảnh báo màu xanh? Bấm More info (Thông tin thêm), rồi Run anyway (Vẫn chạy).',installHelp:'Cách cài từng bước →',navSupport:'Hỗ trợ',skip:'Chuyển tới nội dung',navFeatures:'Tính năng',navDownload:'Tải FreeInk',heroLine1:'Ghi lại',heroLine2:'mọi ý tưởng',heroDesc:'App viết tay miễn phí cho Windows và Mac. Viết lên PDF, chừa chỗ giải bài, sửa tệp Word. Không cần mạng.',downloadWin:'Tải cho Windows',otherDownloads:'Tải cho Mac',heroNote:'Miễn phí mãi mãi · Không cần tài khoản · Không quảng cáo',trust1Title:'Miễn phí',trust1Desc:'Không phải trả tiền, bây giờ hay sau này.',trust2Title:'Không cần mạng',trust2Desc:'Ghi chú nằm trên máy của bạn.',trust3Title:'Luôn sắc nét',trust3Desc:'Phóng to hay in ra, nét viết không bị mờ.',featuresTitle:"Bạn có thể làm gì|với FreeInk?",featuresDesc:"Chọn một tính năng để xem vị trí và cách dùng ngay trên giao diện FreeInk.",feat1Title:"Viết và đánh dấu",feat1Body:"Nhấn bút mạnh hơn để nét đậm hơn. Dùng Khoanh chọn để di chuyển hình vẽ hoặc chép sang ghi chú khác.",feat2Title:"Sắp xếp trang ghi chú",feat2Body:"Thêm trang, đổi giấy kẻ ngang sang ô vuông hoặc tìm ghi chú theo tên.",feat3Title:"Chừa chỗ trong PDF",feat3Body:'Bấm Enter sau câu hỏi. Phần bên dưới dời xuống cùng nét viết để bạn có chỗ giải.',feat4Title:"Sửa tệp Word",feat4Body:'Gõ chữ và viết tay ngay trong tệp Word. Mở bằng Word vẫn sửa tiếp được.',feat5Title:'Giữ ghi chú an toàn',feat5Body:'FreeInk tự sao lưu mỗi ngày. Cắm thêm USB để giữ bản thứ hai.',feat6Title:'Chia sẻ và in',feat6Body:'Lưu ghi chú thành PDF hoặc ảnh để gửi đi. Xem trước từng trang rồi mới in.',previewAlt:'FreeInk với một ghi chú vật lý: nét bút, đánh dấu, hình vẽ và chữ trên giấy kẻ dòng',downloadTitle:'Tải FreeInk',downloadDesc:'Chọn loại máy của bạn. Không cần tạo tài khoản.',windowsDesc:'Cho Windows 10 và 11. Dùng được với chuột, bảng vẽ hoặc màn hình có bút.',latest:'BẢN MỚI NHẤT',windowsExe:'Tải cho Windows',windowsPortable:'Dùng ngay, không cần cài',macDesc:'Cho máy Mac dùng chip Apple (M1 trở lên).',macDmg:'Tải cho Mac',macWarning:'Kéo FreeInk vào Applications (Ứng dụng). Lần đầu mở bị Mac chặn? Vào Cài đặt hệ thống → Quyền riêng tư & Bảo mật, bấm Vẫn mở.',allReleases:'Tất cả phiên bản →',faqTitle:'Câu hỏi thường gặp.',faq1Q:'FreeInk có thực sự miễn phí không?',faq1A:'Có. Không phải trả tiền, không cần tạo tài khoản. FreeInk là phần mềm mã nguồn mở, nghĩa là ai cũng xem được cách nó được làm ra.',faq2Q:'Ghi chú được lưu ở đâu?',faq2A:'Trên máy của bạn. FreeInk tự lưu khi bạn viết và tự sao lưu mỗi ngày. Ghi chú không tự chuyển sang máy khác; phần Hướng dẫn chỉ cách mang chúng theo.',faq3Q:'Nét viết trong PDF có bị mờ không?',faq3A:'Không. Phóng to bao nhiêu thì nét viết và chữ trong PDF vẫn rõ. Riêng ảnh chụp và trang quét thì chỉ rõ như bản gốc.',faq4Q:'Có mở được tệp PDF và Word không?',faq4A:'Có, chỉ cần kéo tệp vào cửa sổ FreeInk. Bạn viết tay lên PDF được, còn với tệp Word thì sửa được cả chữ.',faq5Q:'Vì sao máy tính cảnh báo khi mở FreeInk?',faq5A:'Windows và Mac cảnh báo mọi app mà người làm chưa mua chứng nhận, và FreeInk chưa có. Chỉ mở tiếp nếu bạn đã tải từ trang này. Trang Hỗ trợ chỉ rõ cần bấm vào đâu.',faq6Q:'Làm sao để có bản mới?',faq6A:'Bạn không cần làm gì: FreeInk tự tải bản mới và cài khi bạn đóng app. Ghi chú vẫn còn nguyên.',moreQuestions:'Cần giúp thêm?',readManual:'Vào trang Hỗ trợ',closingTitle:'Bắt đầu|viết thôi.',closingDesc:'Tải về, mở lên và viết. Chỉ vậy thôi.',closingButton:'Tải miễn phí',footerDesc:'App viết tay miễn phí.',footerSource:'Mã nguồn',footerManual:'Hướng dẫn',footerLicense:'Giấy phép MIT',footerIndependent:'Dự án mã nguồn mở độc lập.',macUnavailable:'Xem bản Mac',macVersionUnavailable:'Xem các bản phát hành',pageTitle:'FreeInk – App ghi chú viết tay và PDF miễn phí cho Windows và Mac',pageDescription:'Viết tay, chừa chỗ trong PDF và sửa tệp Word khi không có mạng. FreeInk là ứng dụng ghi chú miễn phí, mã nguồn mở cho Windows và Mac.'
 }
};
const storageKey='freeink-website-language';let currentLang='en';let macAvailable=true;
function lineBreakText(node,value){const parts=value.split('|');node.replaceChildren();parts.forEach((s,i)=>{if(i)node.append(document.createElement('br'));node.append(document.createTextNode(s))})}
function translateNode(node,value,key){if(key==='featuresTitle'||key==='closingTitle'){lineBreakText(node,value);return}if(node.querySelector('svg, span')){for(const child of node.childNodes){if(child.nodeType===Node.TEXT_NODE){child.nodeValue=value;return}}}node.textContent=value}
const bilingual = [...document.querySelectorAll('[data-vi]')].map(node => [node, node.textContent]);
const englishTitle = document.title;
const description = document.querySelector('meta[name="description"]');
const englishDescription = description.content;
const menu = document.querySelector('.menu-toggle');
const links = document.getElementById('nav-content');

function setMenu(open) {
  links.classList.toggle('is-open', open);
  menu.setAttribute('aria-expanded', String(open));
  const labels = currentLang === 'vi' ? ['Mở menu', 'Đóng menu'] : ['Open navigation', 'Close navigation'];
  menu.setAttribute('aria-label', labels[Number(open)]);
}

function setLanguage(lang) {
  currentLang = lang === 'vi' ? 'vi' : 'en';
  const vi = currentLang === 'vi';
  const dict = translations[currentLang];
  document.documentElement.lang = currentLang;
  document.querySelectorAll('[data-i18n]').forEach(node => {
    const key = node.dataset.i18n;
    if (Object.hasOwn(dict, key)) translateNode(node, dict[key], key);
  });
  bilingual.forEach(([node,en]) => { node.textContent = vi ? node.dataset.vi : en; });
  document.querySelectorAll('.lang-btn').forEach(button => {
    const active = button.dataset.lang === currentLang;
    button.classList.toggle('is-active', active);
    button.setAttribute('aria-pressed', String(active));
  });
  document.title = vi ? document.body.dataset.titleVi || dict.pageTitle : englishTitle;
  description.content = vi ? document.body.dataset.descriptionVi || dict.pageDescription : englishDescription;
  document.querySelector('.nav-shell').ariaLabel = vi ? 'Điều hướng chính' : 'Primary navigation';
  document.querySelector('.language-picker').ariaLabel = vi ? 'Ngôn ngữ' : 'Website language';
  document.querySelectorAll('.contents').forEach(node => node.ariaLabel = vi ? 'Trong trang này' : 'On this page');
  setMenu(links.classList.contains('is-open'));
  const shot = document.getElementById('preview-image');
  if (shot) {
    if (!shot.dataset.plate) shot.src = vi ? 'assets/freeink-editor-vi.png' : 'assets/freeink-editor.png';
    shot.alt = dict.previewAlt;
  }
  loadPlates();
  if (!macAvailable) {
    document.querySelector('#download-dmg [data-i18n]').textContent = dict.macUnavailable;
    document.querySelector('.download-mac [data-version]').textContent = dict.macVersionUnavailable;
  }
  document.dispatchEvent(new Event('languagechange'));
  try { localStorage.setItem(storageKey, currentLang); } catch {}
}
const url = new URL(location.href);
let preferred;
try { preferred = localStorage.getItem(storageKey); } catch {}
setLanguage(url.searchParams.get('lang') || preferred || ((navigator.language || "").startsWith('vi') ? 'vi' : 'en'));
document.querySelectorAll('.lang-btn').forEach(button => button.addEventListener('click', () => {
  setLanguage(button.dataset.lang);
  setMenu(false);
  const current = new URL(location.href);
  current.searchParams.set('lang',currentLang);
  history.replaceState(null,'',current);
}));
menu.addEventListener('click', () => setMenu(!links.classList.contains('is-open')));
document.addEventListener('click', event => {
  if (links.classList.contains('is-open') && !event.target.closest('.nav-shell')) setMenu(false);
});
links.querySelectorAll('a').forEach(link => link.addEventListener('click', () => setMenu(false)));
document.addEventListener('keydown', event => {
  if (event.key === 'Escape' && links.classList.contains('is-open')) {
    setMenu(false);
    menu.focus();
  }
});
const chapters = [...document.querySelectorAll('.contents a')].map(link => [link, document.getElementById(link.hash.slice(1))]);
function markChapter() {
  const now = chapters.findLast(([, part]) => part.getBoundingClientRect().top < innerHeight * .4) || chapters[0];
  chapters.forEach(([link]) => link === now[0] ? link.setAttribute('aria-current', 'true') : link.removeAttribute('aria-current'));
}
if (chapters.length) {
  addEventListener('scroll', markChapter, { passive: true });
  markChapter();
}
document.getElementById('year').textContent = String(new Date().getFullYear());
const releasePage='https://github.com/freeink-app/freeink/releases';
function setLink(id,url){const anchor=document.getElementById(id);if(anchor && /^https:\/\/github\.com\/freeink-app\/freeink\/releases(?:\/|$)/.test(url))anchor.href=url}
function assetUrl(asset){const value=asset?.browser_download_url;return typeof value==='string'&&/^https:\/\/github\.com\/freeink-app\/freeink\/releases\/download\//.test(value)?value:null}
async function loadLatestRelease(){try{const controller=new AbortController();const timeout=setTimeout(()=>controller.abort(),5500);let resp;try{resp=await fetch('https://api.github.com/repos/freeink-app/freeink/releases/latest',{signal:controller.signal,headers:{Accept:'application/vnd.github+json'}})}finally{clearTimeout(timeout)}if(!resp.ok)return;const latest=await resp.json();if(latest.draft||latest.prerelease||!/^v\d+\.\d+\.\d+$/.test(latest.tag_name)||!Array.isArray(latest.assets))return;const assets=latest.assets;const find=(regex)=>assets.find(a=>regex.test(a.name)&&assetUrl(a));const portable=find(/^FreeInk-\d+\.\d+\.\d+-rust-windows-x64\.exe$/),exe=find(/^FreeInk-\d+\.\d+\.\d+-setup\.exe$/)||portable,dmg=find(/^FreeInk-\d+\.\d+\.\d+-rust-macos-arm64\.dmg$/);setLink('hero-windows',exe?assetUrl(exe):releasePage);setLink('download-exe',exe?assetUrl(exe):releasePage);setLink('download-portable',portable?assetUrl(portable):releasePage);setLink('download-dmg',dmg?assetUrl(dmg):releasePage);document.querySelectorAll('.download-windows [data-version]').forEach(el=>el.textContent=latest.tag_name);macAvailable=Boolean(dmg);document.querySelector('.download-mac [data-version]').textContent=dmg?latest.tag_name:translations[currentLang].macVersionUnavailable;const macLabel=document.querySelector('#download-dmg [data-i18n]');if(macLabel)macLabel.textContent=translations[currentLang][dmg?'macDmg':'macUnavailable'];}catch(error){/* Fallback links to the last verified assets remain usable. */}}
if (document.getElementById("download-exe")) loadLatestRelease();
})();
