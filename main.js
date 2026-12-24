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
  skip:'Skip to content',navFeatures:'Features',navFaq:'FAQ',navDownload:'Get FreeInk',heroLine1:'Make room for',heroLine2:'every idea',heroDesc:"Write by hand, make room for answers in a PDF or edit a Word file. FreeInk saves your notes offline on Windows and Mac.",downloadWin:'Download for Windows',otherDownloads:'Other downloads',heroNote:'Open source · Free forever · No account needed',trust1Title:'Truly free',trust1Desc:'No subscriptions, ever.',trust2Title:'Offline-first',trust2Desc:'Your notes stay on your device.',trust3Title:'Vector-sharp',trust3Desc:'Zoom way in, stay crystal clear.',featuresTitle:"What can you do|with FreeInk?",featuresDesc:"Choose a feature to see where it is in the app and how to use it.",feat1Title:"Write and highlight",feat1Body:"Vary the line width with pen pressure. Move a diagram or copy it to another note with the lasso.",feat2Title:"Organize your pages",feat2Body:"Add a page, switch from ruled to graph paper or find a notebook by title.",feat3Title:"Make space in a PDF",feat3Body:"Press Enter after a question. The rest of the page moves down with your handwriting, even on a scan.",feat4Title:"Edit Word files",feat4Body:"Type in a .docx and write in the margins. Ink moves with its paragraph and stays editable in Word.",feat5Title:"Back up your library",feat5Body:"FreeInk makes a daily copy. Choose a USB drive or a cloud folder to keep a second copy.",feat6Title:"Export and print",feat6Body:"Export sharp vector PDFs, PNGs or JPGs. Preview a page before sending it to the printer.",previewAlt:'FreeInk with a physics note: ink, highlighter, shapes and text on ruled paper',downloadTitle:'Your next idea is waiting.',downloadDesc:'Choose your platform and get creating. No account or subscription required.',windowsDesc:'For Windows 10 and 11, with a mouse, pen tablet or pen display. The installer needs no administrator rights.',latest:'LATEST RELEASE',windowsExe:'Download installer',windowsPortable:'Use it without installing',windowsMsi:'Old FreeInk installed from an MSI? Get the new one',macDesc:'For Macs with Apple silicon. Intel Macs can use version 1.0.1.',unsigned:'NOT SIGNED YET',macPkg:'Download .PKG',macWarning:'Not signed by Apple yet: macOS asks you to allow it the first time you open it.',allReleases:'View all GitHub Releases →',faqTitle:'A few quick answers.',faq1Q:'Is FreeInk really free?',faq1A:'Yes. FreeInk is an independent, MIT-licensed open-source project. There are no subscriptions or account requirements.',faq2Q:'Where are my notes saved?',faq2A:"Your notes save automatically on this device. FreeInk makes a daily backup while open. Choose Save → Automatic backup to keep another copy on a USB drive or in a cloud folder. There is no live sync.",faq3Q:'Will my PDF handwriting look blurry?',faq3A:'No. Ink and shapes are vectors, and a PDF you wrote on keeps its own text and vectors. Only photos and scans are limited by their original resolution.',faq4Q:'Can I import PDF and Word documents?',faq4A:'Yes. You write directly on the pages of a PDF. You also edit and write by hand in Word files (.docx), and save them as Word files. PDFs with a password open once you type it. FreeInk cannot open PDFs over 300 MB.',faq5Q:'Why does my computer warn about FreeInk?',faq5A:'The app is not signed yet, so Windows and macOS warn you on the first start. Only allow it if you downloaded it from this page or from GitHub and trust the source.',faq6Q:'How do updates work?',faq6A:'FreeInk looks for new versions by itself and installs them when you close it, or at once when you click Restart to update. A Mac may need your confirmation. On Windows, use Updates in the old app or install the new MSI if you used an MSI originally.',moreQuestions:'Still have a question?',readManual:'Read the bilingual user guide',closingTitle:'Go make something|amazing.',closingDesc:'Your next favorite idea is just a stroke away.',closingButton:'Start writing for free',footerDesc:'More freedom for your ideas. Built openly and shared freely.',footerSource:'Source code',footerManual:'User guide',footerIssues:'Report a bug',footerLicense:'MIT license',footerIndependent:'Independent open-source project.',macUnavailable:'Find Mac builds',macVersionUnavailable:'See releases',pageTitle:'FreeInk — Make room for every idea',pageDescription:'Write by hand, make space in PDFs and edit Word files offline. FreeInk is a free, open-source notebook for Windows and Mac.'
 },
 vi:{
  skip:'Chuyển tới nội dung',navFeatures:'Tính năng',navFaq:'Giải đáp',navDownload:'Tải FreeInk',heroLine1:'Ghi lại',heroLine2:'mọi ý tưởng',heroDesc:"Viết tay, chừa chỗ giải bài trong PDF hoặc sửa tệp Word. FreeInk tự lưu ghi chú trên Windows và Mac, kể cả khi không có mạng.",downloadWin:'Tải cho Windows',otherDownloads:'Bản tải khác',heroNote:'Mã nguồn mở · Miễn phí · Không cần tài khoản',trust1Title:'Miễn phí',trust1Desc:'Không có phí định kỳ.',trust2Title:'Ưu tiên ngoại tuyến',trust2Desc:'Ghi chú nằm trên thiết bị.',trust3Title:'Sắc nét khi phóng to',trust3Desc:'Nét vẽ được xuất dạng vector.',featuresTitle:"Bạn có thể làm gì|với FreeInk?",featuresDesc:"Chọn một tính năng để xem vị trí và cách dùng ngay trên giao diện FreeInk.",feat1Title:"Viết và đánh dấu",feat1Body:"Nhấn bút mạnh hơn để nét đậm hơn. Dùng Khoanh chọn để di chuyển hình vẽ hoặc chép sang ghi chú khác.",feat2Title:"Sắp xếp trang ghi chú",feat2Body:"Thêm trang, đổi giấy kẻ ngang sang ô vuông hoặc tìm ghi chú theo tên.",feat3Title:"Chừa chỗ trong PDF",feat3Body:"Bấm Enter sau câu hỏi. Nội dung bên dưới dịch xuống cùng nét viết, kể cả trên bản quét.",feat4Title:"Sửa tệp Word",feat4Body:"Gõ chữ và viết tay trong tệp .docx. Nét bút đi theo đoạn văn và vẫn sửa được trong Word.",feat5Title:"Sao lưu ghi chú",feat5Body:"FreeInk tự sao lưu mỗi ngày. Chọn thêm ổ USB hoặc thư mục đám mây để giữ bản sao thứ hai.",feat6Title:"Xuất tệp và in",feat6Body:"Xuất PDF với nét bút dạng vector hoặc lưu ảnh PNG, JPG. Xem trước từng trang trước khi in.",previewAlt:'FreeInk với một ghi chú vật lý: nét bút, đánh dấu, hình vẽ và chữ trên giấy kẻ dòng',downloadTitle:'Ý tưởng tiếp theo đang chờ.',downloadDesc:'Chọn hệ điều hành và bắt đầu sáng tạo. Không cần tài khoản hay đăng ký gói.',windowsDesc:'Cho Windows 10 và 11, dùng chuột, bảng vẽ hoặc màn hình có bút. Bộ cài không cần quyền quản trị viên.',latest:'PHIÊN BẢN MỚI NHẤT',windowsExe:'Tải bộ cài',windowsPortable:'Dùng ngay, không cần cài',windowsMsi:'FreeInk cũ cài bằng MSI? Tải bản MSI mới',macDesc:'Cho máy Mac chip Apple. Mac Intel có thể dùng phiên bản 1.0.1.',unsigned:'CHƯA KÝ SỐ',macPkg:'Tải file .PKG',macWarning:'Chưa được Apple ký số: macOS sẽ yêu cầu bạn cho phép khi mở lần đầu.',allReleases:'Xem các bản phát hành GitHub →',faqTitle:'Một vài câu hỏi thường gặp.',faq1Q:'FreeInk có thực sự miễn phí không?',faq1A:'Có. FreeInk là phần mềm độc lập, mã nguồn mở theo giấy phép MIT. Không có phí định kỳ và không bắt buộc tạo tài khoản.',faq2Q:'Ghi chú được lưu ở đâu?',faq2A:"Ghi chú tự lưu trên máy. Khi mở, FreeInk tạo bản sao mỗi ngày. Chọn Lưu → Sao lưu tự động để giữ thêm bản sao trên USB hoặc trong thư mục đám mây. Ứng dụng chưa đồng bộ trực tiếp.",faq3Q:'PDF có bị vỡ nét khi phóng to không?',faq3A:'Không. Nét viết và hình dạng là vector, còn PDF bạn viết lên giữ nguyên chữ và vector gốc. Chỉ ảnh chụp và bản quét phụ thuộc độ phân giải ban đầu.',faq4Q:'Có thể nhập PDF và Word không?',faq4A:'Có. Bạn viết thẳng lên trang PDF. Bạn cũng sửa chữ và viết tay ngay trong tệp Word (.docx), và lưu lại thành tệp Word. PDF có mật khẩu mở được sau khi bạn nhập mật khẩu. FreeInk chưa mở được PDF lớn hơn 300 MB.',faq5Q:'Vì sao máy tính cảnh báo khi mở FreeInk?',faq5A:'Ứng dụng chưa ký số nên Windows và macOS sẽ cảnh báo khi mở lần đầu. Chỉ cho phép nếu bạn tải từ trang này hoặc từ GitHub và tin tưởng nguồn.',faq6Q:'Cập nhật ứng dụng như thế nào?',faq6A:'FreeInk tự tìm bản mới và cài khi bạn đóng ứng dụng, hoặc ngay khi bấm Khởi động lại để cập nhật. Trên Mac có thể cần bạn xác nhận. Trên Windows, bấm Cập nhật trong ứng dụng cũ. Nếu trước đây bạn cài bằng MSI, hãy cài bản MSI mới.',moreQuestions:'Bạn vẫn còn thắc mắc?',readManual:'Xem hướng dẫn sử dụng song ngữ',closingTitle:'Bắt đầu tạo nên|điều tuyệt vời.',closingDesc:'Một nét bút có thể khởi đầu ý tưởng lớn.',closingButton:'Bắt đầu viết miễn phí',footerDesc:'Thêm tự do cho mọi ý tưởng. Phát triển công khai, chia sẻ miễn phí.',footerSource:'Mã nguồn',footerManual:'Hướng dẫn',footerIssues:'Báo lỗi',footerLicense:'Giấy phép MIT',footerIndependent:'Dự án mã nguồn mở độc lập.',macUnavailable:'Xem bản Mac',macVersionUnavailable:'Xem các bản phát hành',pageTitle:'FreeInk — Không gian cho mọi ý tưởng',pageDescription:'Viết tay, chừa chỗ trong PDF và sửa tệp Word khi không có mạng. FreeInk là ứng dụng ghi chú miễn phí, mã nguồn mở cho Windows và Mac.'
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
    document.querySelector('#download-pkg [data-i18n]').textContent = dict.macUnavailable;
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
const releasePage='https://github.com/huythedev/freeink/releases';
function setLink(id,url){const anchor=document.getElementById(id);if(anchor && /^https:\/\/github\.com\/huythedev\/freeink\/releases(?:\/|$)/.test(url))anchor.href=url}
function assetUrl(asset){const value=asset?.browser_download_url;return typeof value==='string'&&/^https:\/\/github\.com\/huythedev\/freeink\/releases\/download\//.test(value)?value:null}
async function loadLatestRelease(){try{const controller=new AbortController();const timeout=setTimeout(()=>controller.abort(),5500);let resp;try{resp=await fetch('https://api.github.com/repos/huythedev/freeink/releases/latest',{signal:controller.signal,headers:{Accept:'application/vnd.github+json'}})}finally{clearTimeout(timeout)}if(!resp.ok)return;const latest=await resp.json();if(latest.draft||latest.prerelease||!/^v\d+\.\d+\.\d+$/.test(latest.tag_name)||!Array.isArray(latest.assets))return;const assets=latest.assets;const find=(regex)=>assets.find(a=>regex.test(a.name)&&assetUrl(a));const portable=find(/^FreeInk-\d+\.\d+\.\d+-rust-windows-x64\.exe$/),exe=find(/^FreeInk-\d+\.\d+\.\d+-setup\.exe$/)||portable,msi=find(/^FreeInk-\d+\.\d+\.\d+-x64\.msi$/),pkg=find(/^FreeInk-\d+\.\d+\.\d+-rust-macos-arm64\.pkg$/);setLink('hero-windows',exe?assetUrl(exe):releasePage);setLink('download-exe',exe?assetUrl(exe):releasePage);setLink('download-portable',portable?assetUrl(portable):releasePage);setLink('download-msi',msi?assetUrl(msi):releasePage);setLink('download-pkg',pkg?assetUrl(pkg):releasePage);document.querySelectorAll('.download-windows [data-version]').forEach(el=>el.textContent=latest.tag_name);macAvailable=Boolean(pkg);document.querySelector('.download-mac [data-version]').textContent=pkg?latest.tag_name:translations[currentLang].macVersionUnavailable;const macLabel=document.querySelector('#download-pkg [data-i18n]');if(macLabel)macLabel.textContent=translations[currentLang][pkg?'macPkg':'macUnavailable'];}catch(error){/* Fallback links to the last verified assets remain usable. */}}
if (document.getElementById("download-exe")) loadLatestRelease();
})();
