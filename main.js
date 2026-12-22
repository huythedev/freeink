/* FreeInk website — no analytics, external runtime libraries or accounts. */
(()=>{'use strict';
const translations={
 en:{
  skip:'Skip to content',navFeatures:'Features',navPreview:'Preview',navFaq:'FAQ',navDownload:'Get FreeInk',eyebrow:'YOUR IDEAS. NO LIMITS. NO PRICE TAG.',heroLine1:'Make room for',heroLine2:'every idea',heroDesc:'Write by hand, mark up PDFs and print your notes. FreeInk saves your work on your computer, even when you’re offline.',downloadWin:'Download for Windows',otherDownloads:'Other downloads',heroNote:'Open source · Free forever · No account needed',floatTop:'Your space to think',floatBottom:'Made to create',trust1Title:'Truly free',trust1Desc:'No subscriptions, ever.',trust2Title:'Offline-first',trust2Desc:'Your notes stay on your device.',trust3Title:'Vector-sharp',trust3Desc:'Zoom way in, stay crystal clear.',featuresKicker:'THE TOOLS YOU NEED',featuresTitle:'A little more freedom|for every thought.',featuresDesc:"Whether it's a quick note or a page full of diagrams, FreeInk gives your ideas room to grow.",feat1Title:'Write like you mean it.',feat1Body:'Pens, pencils and highlighters that follow your pressure, plus shapes, a ruler and two kinds of eraser.',feat2Title:'Pages for every project.',feat2Body:'Keep everything together with multiple pages, searchable notebooks and paper templates.',feat3Title:'Export without the blur.',feat3Body:'Ink exports as real PDF vectors, and the PDF pages you wrote on keep their original quality. You can print, too.',feat4Title:'Bring your files along.',feat4Body:'Write on your PDFs, turn Word documents into text you can edit, and paste or drop pictures.',feat5Title:'Keep your thoughts yours.',feat5Body:'Local autosave, editable .freeink backups and no account required. Your work stays in your hands.',feat6Title:'Open source. Open possibilities.',feat6Body:'Made in the open, free to use and improve. See the code, contribute, or make it your own.',previewKicker:'A PEEK INSIDE',previewTitle:'An actual look at FreeInk.',previewDesc:'A calm workspace built around your page, with a light and a dark theme.',previewCaption:'FreeInk · Sample notebook',previewAlt:'FreeInk with a physics note: ink, highlighter, shapes and text on ruled paper',previewLink:'Explore the source code',downloadKicker:'READY WHEN YOU ARE',downloadTitle:'Your next idea is waiting.',downloadDesc:'Choose your platform and get creating. No account or subscription required.',windowsDesc:'For Windows 10 and 11, with a mouse, pen tablet or pen display. The installer needs no administrator rights.',latest:'LATEST RELEASE',windowsExe:'Download installer',windowsPortable:'Use it without installing',windowsMsi:'Old FreeInk installed from an MSI? Get the new one',macDesc:'For Macs with Apple silicon. Intel Macs can use version 1.0.1.',unsigned:'NOT SIGNED YET',macPkg:'Download .PKG',macWarning:'Not signed by Apple yet: macOS asks you to allow it the first time you open it.',downloadHelp:'Want all versions or source files?',allReleases:'View all GitHub Releases →',faqKicker:'GOOD TO KNOW',faqTitle:'A few quick answers.',faq1Q:'Is FreeInk really free?',faq1A:'Yes. FreeInk is an independent, MIT-licensed open-source project. There are no subscriptions or account requirements.',faq2Q:'Where are my notes saved?',faq2A:'On your own device, saved while you write. There is no cloud sync. Use Save ▸ Back up all notes regularly, especially before you change computers.',faq3Q:'Will my PDF handwriting look blurry?',faq3A:'No. Ink and shapes are vectors, and a PDF you wrote on keeps its own text and vectors. Only photos and scans are limited by their original resolution.',faq4Q:'Can I import PDF and Word documents?',faq4A:'Yes. You write directly on the pages of a PDF. Word files (.docx) become text you can edit, with their pictures but without complex layouts. PDFs with a password open once you type it. FreeInk cannot open PDFs over 300 MB.',faq5Q:'Why does my computer warn about FreeInk?',faq5A:'The app is not signed yet, so Windows and macOS warn you on the first start. Only allow it if you downloaded it from this page or from GitHub and trust the source.',faq6Q:'How do updates work?',faq6A:'FreeInk looks for new versions by itself and installs them when you close it, or at once when you click Restart to update. A Mac may need your confirmation. On Windows, use Updates in the old app or install the new MSI if you used an MSI originally.',moreQuestions:'Still have a question?',readManual:'Read the bilingual user guide',closingKicker:'A BLANK PAGE IS A NEW BEGINNING',closingTitle:'Go make something|amazing.',closingDesc:'Your next favorite idea is just a stroke away.',closingButton:'Start writing for free',footerDesc:'More freedom for your ideas. Built openly and shared freely.',footerSource:'Source code',footerManual:'User guide',footerIssues:'Report a bug',footerLicense:'MIT license',footerIndependent:'Independent open-source project.',macUnavailable:'Find Mac builds',macVersionUnavailable:'See releases',pageTitle:'FreeInk — Make room for every idea',pageDescription:'FreeInk is a free, open-source handwriting and note-taking app for Windows and macOS. Draw, organize notes, import files, and export beautifully sharp vector PDFs.'
 },
 vi:{
  skip:'Chuyển tới nội dung',navFeatures:'Tính năng',navPreview:'Giao diện',navFaq:'Giải đáp',navDownload:'Tải FreeInk',eyebrow:'Ý TƯỞNG CỦA BẠN. TỰ DO SÁNG TẠO.',heroLine1:'Ghi lại',heroLine2:'mọi ý tưởng',heroDesc:'Viết tay, ghi chú trực tiếp lên PDF và in ngay trong ứng dụng. FreeInk tự lưu ghi chú trên máy, kể cả khi bạn không có mạng.',downloadWin:'Tải cho Windows',otherDownloads:'Bản tải khác',heroNote:'Mã nguồn mở · Miễn phí · Không cần tài khoản',floatTop:'Góc viết của bạn',floatBottom:'Thỏa sức sáng tạo',trust1Title:'Miễn phí',trust1Desc:'Không có phí định kỳ.',trust2Title:'Ưu tiên ngoại tuyến',trust2Desc:'Ghi chú nằm trên thiết bị.',trust3Title:'Sắc nét khi phóng to',trust3Desc:'Nét vẽ được xuất dạng vector.',featuresKicker:'MỌI CÔNG CỤ BẠN CẦN',featuresTitle:'Tự do hơn|trong từng ý tưởng.',featuresDesc:'Từ những ghi chú nhỏ đến trang sơ đồ phức tạp, FreeInk luôn có chỗ cho ý tưởng của bạn.',feat1Title:'Viết theo cách của bạn.',feat1Body:'Bút mực, bút chì và bút đánh dấu theo lực nhấn, cùng hình dạng, thước và hai kiểu tẩy.',feat2Title:'Nhiều trang, nhiều ý tưởng.',feat2Body:'Quản lý ghi chú theo nhiều trang, tìm kiếm sổ tay và chọn mẫu giấy phù hợp.',feat3Title:'Xuất PDF không bị nhòe.',feat3Body:'Nét viết xuất thành vector, còn trang PDF bạn viết lên giữ nguyên chất lượng gốc. Bạn cũng có thể in ngay trong ứng dụng.',feat4Title:'Nhập tài liệu dễ dàng.',feat4Body:'Viết thẳng lên PDF, chuyển tài liệu Word thành văn bản sửa được, dán hoặc thả ảnh vào trang.',feat5Title:'Ghi chú là của bạn.',feat5Body:'Tự động lưu trên thiết bị, sao lưu .freeink để chỉnh sửa và không cần tài khoản.',feat6Title:'Mã nguồn mở. Tự do sáng tạo.',feat6Body:'Dự án được phát triển công khai, miễn phí sử dụng và cải tiến. Xem mã nguồn và đóng góp nếu muốn.',previewKicker:'GÓC NHÌN THỰC TẾ',previewTitle:'Một góc giao diện FreeInk.',previewDesc:'Không gian gọn gàng, tập trung vào trang viết, có giao diện sáng và tối.',previewCaption:'FreeInk · Ghi chú mẫu',previewAlt:'FreeInk với một ghi chú vật lý: nét bút, đánh dấu, hình vẽ và chữ trên giấy kẻ dòng',previewLink:'Khám phá mã nguồn',downloadKicker:'BẮT ĐẦU NGAY',downloadTitle:'Ý tưởng tiếp theo đang chờ.',downloadDesc:'Chọn hệ điều hành và bắt đầu sáng tạo. Không cần tài khoản hay đăng ký gói.',windowsDesc:'Cho Windows 10 và 11, dùng chuột, bảng vẽ hoặc màn hình có bút. Bộ cài không cần quyền quản trị viên.',latest:'PHIÊN BẢN MỚI NHẤT',windowsExe:'Tải bộ cài',windowsPortable:'Dùng ngay, không cần cài',windowsMsi:'FreeInk cũ cài bằng MSI? Tải bản MSI mới',macDesc:'Cho máy Mac chip Apple. Mac Intel có thể dùng phiên bản 1.0.1.',unsigned:'CHƯA KÝ SỐ',macPkg:'Tải file .PKG',macWarning:'Chưa được Apple ký số: macOS sẽ yêu cầu bạn cho phép khi mở lần đầu.',downloadHelp:'Bạn muốn xem phiên bản khác hoặc mã nguồn?',allReleases:'Xem các bản phát hành GitHub →',faqKicker:'THÔNG TIN HỮU ÍCH',faqTitle:'Một vài câu hỏi thường gặp.',faq1Q:'FreeInk có thực sự miễn phí không?',faq1A:'Có. FreeInk là phần mềm độc lập, mã nguồn mở theo giấy phép MIT. Không có phí định kỳ và không bắt buộc tạo tài khoản.',faq2Q:'Ghi chú được lưu ở đâu?',faq2A:'Trên chính máy của bạn, tự lưu trong lúc viết. Không có đồng bộ đám mây. Hãy dùng Lưu ▸ Sao lưu tất cả ghi chú thường xuyên, nhất là trước khi đổi máy.',faq3Q:'PDF có bị vỡ nét khi phóng to không?',faq3A:'Không. Nét viết và hình dạng là vector, còn PDF bạn viết lên giữ nguyên chữ và vector gốc. Chỉ ảnh chụp và bản quét phụ thuộc độ phân giải ban đầu.',faq4Q:'Có thể nhập PDF và Word không?',faq4A:'Có. Bạn viết thẳng lên trang PDF. Tệp Word (.docx) trở thành văn bản sửa được, giữ được ảnh nhưng không giữ bố cục phức tạp. PDF có mật khẩu mở được sau khi bạn nhập mật khẩu. FreeInk chưa mở được PDF lớn hơn 300 MB.',faq5Q:'Vì sao máy tính cảnh báo khi mở FreeInk?',faq5A:'Ứng dụng chưa ký số nên Windows và macOS sẽ cảnh báo khi mở lần đầu. Chỉ cho phép nếu bạn tải từ trang này hoặc từ GitHub và tin tưởng nguồn.',faq6Q:'Cập nhật ứng dụng như thế nào?',faq6A:'FreeInk tự tìm bản mới và cài khi bạn đóng ứng dụng, hoặc ngay khi bấm Khởi động lại để cập nhật. Trên Mac có thể cần bạn xác nhận. Trên Windows, bấm Cập nhật trong ứng dụng cũ. Nếu trước đây bạn cài bằng MSI, hãy cài bản MSI mới.',moreQuestions:'Bạn vẫn còn thắc mắc?',readManual:'Xem hướng dẫn sử dụng song ngữ',closingKicker:'TRANG GIẤY TRẮNG, KHỞI ĐẦU MỚI',closingTitle:'Bắt đầu tạo nên|điều tuyệt vời.',closingDesc:'Một nét bút có thể khởi đầu ý tưởng lớn.',closingButton:'Bắt đầu viết miễn phí',footerDesc:'Thêm tự do cho mọi ý tưởng. Phát triển công khai, chia sẻ miễn phí.',footerSource:'Mã nguồn',footerManual:'Hướng dẫn',footerIssues:'Báo lỗi',footerLicense:'Giấy phép MIT',footerIndependent:'Dự án mã nguồn mở độc lập.',macUnavailable:'Xem bản Mac',macVersionUnavailable:'Xem các bản phát hành',pageTitle:'FreeInk — Không gian cho mọi ý tưởng',pageDescription:'FreeInk là ứng dụng ghi chú viết tay miễn phí, mã nguồn mở cho Windows và macOS. Viết, vẽ, nhập tài liệu và xuất PDF vector sắc nét.'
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
    shot.src = vi ? 'assets/freeink-editor-vi.png' : 'assets/freeink-editor.png';
    shot.alt = dict.previewAlt;
  }
  if (!macAvailable) {
    document.querySelector('#download-pkg [data-i18n]').textContent = dict.macUnavailable;
    document.querySelector('.download-mac [data-version]').textContent = dict.macVersionUnavailable;
  }
  try { localStorage.setItem(storageKey, currentLang); } catch {}
}
const url = new URL(location.href);
let preferred;
try { preferred = localStorage.getItem(storageKey); } catch {}
setLanguage(url.searchParams.get('lang') || preferred || ((navigator.language || "").startsWith('vi') ? 'vi' : 'en'));
document.querySelectorAll('.lang-btn').forEach(button => button.addEventListener('click', () => {
  setLanguage(button.dataset.lang);
  const current = new URL(location.href);
  current.searchParams.set('lang',currentLang);
  history.replaceState(null,'',current);
}));
menu.addEventListener('click', () => setMenu(!links.classList.contains('is-open')));
links.querySelectorAll('a').forEach(link => link.addEventListener('click', () => setMenu(false)));
document.addEventListener('keydown', event => {
  if (event.key === 'Escape' && links.classList.contains('is-open')) {
    setMenu(false);
    menu.focus();
  }
});
document.getElementById('year').textContent = String(new Date().getFullYear());
const releasePage='https://github.com/huythedev/freeink/releases';
function setLink(id,url){const anchor=document.getElementById(id);if(anchor && /^https:\/\/github\.com\/huythedev\/freeink\/releases(?:\/|$)/.test(url))anchor.href=url}
function assetUrl(asset){const value=asset?.browser_download_url;return typeof value==='string'&&/^https:\/\/github\.com\/huythedev\/freeink\/releases\/download\//.test(value)?value:null}
async function loadLatestRelease(){try{const controller=new AbortController();const timeout=setTimeout(()=>controller.abort(),5500);let resp;try{resp=await fetch('https://api.github.com/repos/huythedev/freeink/releases/latest',{signal:controller.signal,headers:{Accept:'application/vnd.github+json'}})}finally{clearTimeout(timeout)}if(!resp.ok)return;const latest=await resp.json();if(latest.draft||latest.prerelease||!/^v\d+\.\d+\.\d+$/.test(latest.tag_name)||!Array.isArray(latest.assets))return;const assets=latest.assets;const find=(regex)=>assets.find(a=>regex.test(a.name)&&assetUrl(a));const portable=find(/^FreeInk-\d+\.\d+\.\d+-rust-windows-x64\.exe$/),exe=find(/^FreeInk-\d+\.\d+\.\d+-setup\.exe$/)||portable,msi=find(/^FreeInk-\d+\.\d+\.\d+-x64\.msi$/),pkg=find(/^FreeInk-\d+\.\d+\.\d+-rust-macos-arm64\.pkg$/);setLink('hero-windows',exe?assetUrl(exe):releasePage);setLink('download-exe',exe?assetUrl(exe):releasePage);setLink('download-portable',portable?assetUrl(portable):releasePage);setLink('download-msi',msi?assetUrl(msi):releasePage);setLink('download-pkg',pkg?assetUrl(pkg):releasePage);document.querySelectorAll('.download-windows [data-version]').forEach(el=>el.textContent=latest.tag_name);macAvailable=Boolean(pkg);document.querySelector('.download-mac [data-version]').textContent=pkg?latest.tag_name:translations[currentLang].macVersionUnavailable;const macLabel=document.querySelector('#download-pkg [data-i18n]');if(macLabel)macLabel.textContent=translations[currentLang][pkg?'macPkg':'macUnavailable'];}catch(error){/* Fallback links to the last verified assets remain usable. */}}
if (document.getElementById("download-exe")) loadLatestRelease();
})();
