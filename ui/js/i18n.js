const S = {
  // sections
  home: ['الرئيسية', 'Home'], files: ['الملفات', 'Files'], tools: ['أدوات الملفات', 'File tools'], space: ['المساحة', 'Space'],
  system: ['النظام', 'System'], protect: ['الحماية', 'Protection'], settings: ['الإعدادات', 'Settings'],
  allTools: ['كل الأدوات', 'All tools'], findTool: ['ابحث عن أداة', 'Find a tool'], soon: ['قريباً', 'Soon'],
  noTool: ['لا توجد أداة بهذا الاسم', 'No tool with this name'], openIt: ['فتح', 'Open'],
  // tools
  t_files: ['مدير الملفات', 'File manager'], d_files: ['تصفح ونسخ ومعاينة', 'Browse, copy and preview'],
  t_rename: ['تغيير الأسماء', 'Bulk rename'], d_rename: ['لملفات كثيرة دفعة واحدة مع معاينة', 'Many files at once, with a preview'],
  t_attr: ['الخصائص', 'Attributes'], d_attr: ['مخفي، للقراءة فقط، التواريخ', 'Hidden, read-only, dates'],
  t_zip: ['ضغط وفك ضغط', 'Compress and extract'], d_zip: ['ZIP و7Z، وفك RAR', 'ZIP and 7Z, and extract RAR'],
  t_conv: ['تحويل الملفات', 'Convert files'], d_conv: ['صور وفيديو وصوت', 'Pictures, video and sound'],
  t_sync: ['مزامنة', 'Sync'], d_sync: ['مطابقة مجلدين أو نسخ احتياطي', 'Match two folders, or back up'],
  t_unlock: ['فتح الملفات المقفلة', 'Unlock files'], d_unlock: ['معرفة البرنامج الذي يقفل الملف', 'See which program holds a file'],
  t_size: ['حجم الفولدرات', 'Folder sizes'], d_size: ['أين ذهبت مساحة القرص', 'Where the disk space went'],
  t_dup: ['الملفات المكررة', 'Duplicates'], d_dup: ['المتطابقة والصور المتشابهة', 'Identical files and similar pictures'],
  t_clean: ['تنظيف النظام', 'Cleaner'], d_clean: ['الملفات المؤقتة والمخلفات', 'Temporary files and leftovers'],
  t_empty: ['الفولدرات الفارغة', 'Empty folders'], d_empty: ['إيجادها وحذفها', 'Find and remove them'],
  t_info: ['معلومات النظام', 'System info'], d_info: ['المعالج والذاكرة والأقراص', 'Processor, memory and disks'],
  t_drv: ['التعاريف', 'Drivers'], d_drv: ['بحث وخزن واستعادة', 'Find, back up and restore'],
  t_apps: ['البرامج', 'Programs'], d_apps: ['إزالة كاملة ومراقبة التنصيب', 'Full removal and install tracking'],
  t_boot: ['بدء التشغيل', 'Startup'], d_boot: ['ما يعمل مع فتح ويندوز', 'What runs when Windows starts'],
  t_disk: ['صحة القرص', 'Disk health'], d_disk: ['الحالة والعمر المتبقي', 'Condition and remaining life'],
  t_vault: ['الخزنة المشفرة', 'Encrypted vault'], d_vault: ['ملفاتك خلف كلمة سر', 'Your files behind a password'],
  t_shred: ['حذف نهائي', 'Shredder'], d_shred: ['للملفات الحساسة', 'For sensitive files'],
  t_undel: ['استعادة المحذوف', 'Undelete'], d_undel: ['ما يمكن إرجاعه من القرص', 'What can be brought back'],
  t_hash: ['سلامة الملف', 'File check'], d_hash: ['مقارنة البصمة Hash', 'Compare hashes'],
  // window, tabs
  min: ['تصغير', 'Minimize'], max: ['تكبير', 'Maximize'], close: ['إغلاق', 'Close'],
  newTab: ['تبويب جديد', 'New tab'], closeTab: ['إغلاق التبويب', 'Close tab'], closeOthers: ['إغلاق التبويبات الأخرى', 'Close other tabs'],
  dupTab: ['تكرار التبويب', 'Duplicate tab'],
  // places
  pc: ['هذا الكمبيوتر', 'This PC'], quick: ['وصول سريع', 'Quick access'], drives: ['الأقراص', 'Drives'],
  desktop: ['سطح المكتب', 'Desktop'], documents: ['المستندات', 'Documents'], downloads: ['التنزيلات', 'Downloads'],
  pictures: ['الصور', 'Pictures'], videos: ['الفيديو', 'Videos'], music: ['الموسيقى', 'Music'],
  fixed: ['قرص محلي', 'Local disk'], removable: ['قرص خارجي', 'Removable disk'], network: ['قرص شبكة', 'Network drive'],
  optical: ['قرص ضوئي', 'Optical drive'], ram: ['قرص ذاكرة', 'RAM disk'], freeOf: ['{0} متاح من {1}', '{0} free of {1}'],
  notReadyD: ['غير جاهز', 'Not ready'],
  favs: ['المفضلة', 'Favourites'], favAdd: ['إضافة إلى المفضلة', 'Add to Favourites'], favDel: ['إزالة من المفضلة', 'Remove from Favourites'], favUp: ['تحريك إلى الأعلى', 'Move up'], favDrop: ['أفلته هنا لإضافته إلى المفضلة', 'Drop here to add to Favourites'],
  sendTo: ['إرسال إلى', 'Send to'], sendHint: ['مع Shift ينقل بدل النسخ', 'Hold Shift to move instead of copy'], folderColor: ['لون المجلد', 'Folder colour'], colorExp: ['إظهار ألوان المجلدات في مستكشف ويندوز أيضاً', 'Show folder colours in File Explorer too'],
  yellow: ['أصفر', 'Yellow'], red: ['أحمر', 'Red'], orange: ['برتقالي', 'Orange'], green: ['أخضر', 'Green'], pink: ['وردي', 'Pink'], grey: ['رمادي', 'Grey'],
  // toolbar
  back: ['رجوع', 'Back'], forward: ['تقدم', 'Forward'], up: ['المجلد الأعلى', 'Up one folder'], refresh: ['تحديث', 'Refresh'],
  address: ['كتابة المسار', 'Type a path'], filter: ['بحث', 'Search'], clear: ['مسح', 'Clear'],
  viewBtn: ['عرض', 'View'], v_details: ['تفاصيل', 'Details'], v_icons: ['أيقونات', 'Icons'], v_thumbs: ['صور مصغرة', 'Thumbnails'],
  sortBy: ['ترتيب حسب', 'Sort by'], groupBy: ['تجميع حسب', 'Group by'], asc: ['تصاعدي', 'Ascending'], desc: ['تنازلي', 'Descending'],
  none: ['بدون', 'None'], name: ['الاسم', 'Name'], size: ['الحجم', 'Size'], type: ['النوع', 'Type'], date: ['التعديل', 'Modified'],
  hidden: ['إظهار الملفات المخفية', 'Show hidden files'], split: ['نافذتان متجاورتان', 'Two panes'], pane: ['لوحة المعاينة', 'Preview panel'],
  // counts
  items: ['{0} عنصر', '{0} items'], oneItem: ['عنصر واحد', '1 item'], twoItems: ['عنصران', '2 items'], fewItems: ['{0} عناصر', '{0} items'],
  selN: ['المحدد: {0}', '{0} selected'], filtered: ['{0} من {1}', '{0} of {1}'],
  empty: ['المجلد فارغ', 'This folder is empty'], noMatch: ['لا توجد نتائج', 'Nothing found'], searching: ['جارٍ البحث…', 'Searching…'], pressEnter: ['اضغط Enter للبحث داخل الملفات', 'Press Enter to search inside the files'],
  sc_here: ['المجلد الحالي', 'Current folder'], sc_sub: ['المجلدات الفرعية', 'Subfolders'], sc_text: ['محتويات الملفات', 'File contents'], sc_all: ['كل الأقراص', 'All drives'], scope: ['مكان البحث', 'Where to search'],
  where: ['المجلد', 'Folder'], results: ['النتائج: {0}', 'Results: {0}'], firstN: ['يظهر أول {0}', 'the first {0} are shown'], openPlace: ['فتح مكان الملف', 'Open its folder'], loading: ['جارٍ الفتح…', 'Opening…'],
  // actions
  open: ['فتح', 'Open'], openTab: ['فتح في تبويب جديد', 'Open in new tab'], openOther: ['فتح في النافذة الأخرى', 'Open in the other pane'],
  openWith: ['فتح باستخدام…', 'Open with…'], look: ['معاينة سريعة', 'Quick look'], cut: ['قص', 'Cut'], copy: ['نسخ', 'Copy'], paste: ['لصق', 'Paste'],
  toOther: ['نسخ إلى النافذة الأخرى', 'Copy to the other pane'], moveOther: ['نقل إلى النافذة الأخرى', 'Move to the other pane'],
  copyPath: ['نسخ المسار', 'Copy path'], rename: ['إعادة تسمية', 'Rename'], del: ['حذف', 'Delete'], delForever: ['حذف نهائي', 'Delete permanently'],
  props: ['خصائص', 'Properties'], winMenu: ['قائمة ويندوز…', 'Windows menu…'], reveal: ['إظهار في مستكشف ويندوز', 'Show in File Explorer'],
  mkdir: ['مجلد جديد', 'New folder'], selectAll: ['تحديد الكل', 'Select all'], invert: ['عكس التحديد', 'Invert selection'], undo: ['تراجع', 'Undo'], redo: ['إعادة', 'Redo'], selectNone: ['إلغاء التحديد', 'Select none'],
  switchPane: ['الانتقال إلى النافذة الأخرى', 'Go to the other pane'], nextTab: ['التبويب التالي', 'Next tab'], prevTab: ['التبويب السابق', 'Previous tab'],
  send: ['نقل أو نسخ', 'Move or copy'], copyHere: ['نسخ إلى {0}', 'Copy to {0}'], moveHere: ['نقل إلى {0}', 'Move to {0}'],
  // preview
  filesN: ['الملفات', 'Files'], dirsN: ['المجلدات', 'Folders'], officeWait: ['جارٍ تجهيز المعاينة…', 'Preparing the preview…'], refreshed: ['تم التحديث', 'Refreshed'],
  fontEn: ['The quick brown fox jumps over the lazy dog', 'The quick brown fox jumps over the lazy dog'], fontAr: ['نص تجريبي لعرض شكل الخط ووضوحه', 'نص تجريبي لعرض شكل الخط ووضوحه'], noArabic: ['هذا الخط لا يحتوي على حروف عربية', 'This font has no Arabic letters'], noLatin: ['هذا الخط لا يحتوي على حروف إنجليزية', 'This font has no English letters'], fontName: ['الخط', 'Font'],
  noSel: ['حدد ملفاً لمعاينته', 'Select a file to preview it'], noPrev: ['لا توجد معاينة لهذا النوع', 'No preview for this type'],
  created: ['الإنشاء', 'Created'], dims: ['الأبعاد', 'Dimensions'], pages: ['الصفحات', 'Pages'], length: ['المدة', 'Length'], textCut: ['يظهر أول ميغابايت فقط', 'Only the first megabyte is shown'],
  prevPage: ['الصفحة السابقة', 'Previous page'], nextPage: ['الصفحة التالية', 'Next page'], pdfBad: ['تعذر عرض ملف PDF', 'This PDF could not be shown'], pdfLock: ['ملف PDF محمي بكلمة سر', 'This PDF needs a password'],
  spaceHint: ['المسطرة لعرض أكبر', 'Space for a larger view'],
  // kinds
  folder: ['مجلد', 'Folder'], k_image: ['صورة', 'Picture'], k_video: ['فيديو', 'Video'], k_audio: ['صوت', 'Sound'], k_pdf: ['مستند PDF', 'PDF document'], k_doc: ['مستند', 'Document'],
  k_sheet: ['جدول', 'Spreadsheet'], k_slides: ['عرض تقديمي', 'Presentation'], k_zip: ['ملف مضغوط', 'Archive'], k_text: ['نص', 'Text'], k_code: ['ملف برمجي', 'Code'],
  k_app: ['برنامج', 'Program'], k_link: ['اختصار', 'Shortcut'], k_other: ['ملف {0}', '{0} file'], k_font: ['خط', 'Font'], k_none: ['ملف', 'File'],
  g_today: ['اليوم', 'Today'], g_yest: ['أمس', 'Yesterday'], g_week: ['هذا الأسبوع', 'This week'], g_month: ['هذا الشهر', 'This month'], g_year: ['هذه السنة', 'This year'], g_old: ['أقدم', 'Older'],
  g_s0: ['فارغ', 'Empty'], g_s1: ['صغير (أقل من 1 MB)', 'Small (under 1 MB)'], g_s2: ['متوسط (1 إلى 100 MB)', 'Medium (1 to 100 MB)'], g_s3: ['كبير (100 MB إلى 1 GB)', 'Large (100 MB to 1 GB)'], g_s4: ['ضخم (أكثر من 1 GB)', 'Huge (over 1 GB)'],
  // jobs
  j_copy: ['نسخ {0} إلى {1}', 'Copying {0} to {1}'], j_move: ['نقل {0} إلى {1}', 'Moving {0} to {1}'], j_trash: ['حذف {0} إلى السلة', 'Sending {0} to the Recycle Bin'],
  j_delete: ['حذف {0} نهائياً', 'Permanently deleting {0}'], j_undo: ['تراجع', 'Undoing'], j_redo: ['إعادة', 'Redoing'], queued: ['في الانتظار', 'Waiting'], paused: ['متوقف مؤقتاً', 'Paused'],
  waiting: ['بانتظار إجابتك', 'Waiting for your answer'], filterS: ['بحث', 'Search'],
  counting: ['جارٍ الحساب…', 'Counting…'], pause: ['إيقاف مؤقت', 'Pause'], resume: ['استئناف', 'Resume'], cancel: ['إلغاء', 'Cancel'],
  left: ['بقي {0}', '{0} left'], sec: ['{0} ث', '{0} s'], minU: ['{0} د', '{0} min'], hourU: ['{0} س', '{0} h'],
  doneFail: ['انتهت العملية وتعذر {0}', 'Finished, but {0} failed'], cancelled: ['أُلغيت العملية', 'Cancelled'],
  trashed: ['نُقل {0} إلى سلة المحذوفات', '{0} moved to the Recycle Bin'], undone: ['تم التراجع', 'Undone'], redone: ['تمت الإعادة', 'Done again'], goneT: ['حُذف {0} نهائياً', '{0} permanently deleted'], showList: ['عرض التفاصيل', 'Show details'],
  // archives
  extract: ['فك الضغط هنا', 'Extract here'], extractTo: ['فك الضغط إلى…', 'Extract to…'], compress: ['ضغط', 'Compress'], compressD: ['ضغط…', 'Compress…'],
  extractM: ['فك الضغط', 'Extract'], extractIn: ['فك الضغط هنا في مجلد «{0}»', 'Extract here to “{0}”'], extractInN: ['فك الضغط هنا، مجلد لكل ملف', 'Extract here, a folder for each'],
  extractToIn: ['فك الضغط إلى… في مجلد «{0}»', 'Extract to… in “{0}”'], extractToInN: ['فك الضغط إلى…، مجلد لكل ملف', 'Extract to…, a folder for each'], extractMore: ['خيارات فك الضغط', 'More ways to extract'], extractMoreT: ['خيارات فك الضغط', 'More ways to extract'],
  sfx: ['ملف يفك نفسه (‎.exe)', 'Self-extracting file (.exe)'], sfxSets: ['خيارات محفوظة', 'Saved options'], sfxSave: ['حفظ الخيارات الحالية…', 'Save these options…'], sfxName: ['اسم للخيارات', 'Name for these options'], sfxUse: ['استخدام', 'Use'], save: ['حفظ', 'Save'],
  sTo: ['الفك إلى', 'Extract to'], sToHint: ['مجلد بجانب الملف', 'A folder next to the file'], sPlaces: ['أماكن شائعة', 'Common places'], pNext: ['بجانب الملف', 'Next to the file'], pDesk: ['سطح المكتب', 'Desktop'], pDocs: ['المستندات', 'Documents'], pProg: ['Program Files (يحتاج صلاحية المسؤول)', 'Program Files (needs administrator rights)'], pUser: ['برامج المستخدم (بدون صلاحية المسؤول)', 'Programs of the user (no administrator rights)'],
  sBefore: ['التشغيل قبل', 'Run before'], sWith: ['ملفات يحتاجها', 'Files it needs'], sFail: ['إذا لم ينجح', 'If it fails'], sStop: ['إيقاف', 'Stop'], sGo: ['متابعة', 'Go on'], sAfter: ['التشغيل بعد', 'Run after'], sArgs: ['معاملات', 'Arguments'], nothing: ['لا شيء', 'Nothing'], nChosen: ['الملفات: {0}', '{0} files'], findFile: ['بحث عن ملف', 'Find a file'], noFile: ['لا يوجد ملف بهذا الاسم', 'No file with this name'],
  sTitle: ['عنوان النافذة', 'Window title'], sText: ['نص النافذة', 'Window text'], sPics: ['الشعار والأيقونة', 'Logo and icon'], sLogo: ['شعار PNG أو JPG', 'Logo, PNG or JPG'], sIcon: ['أيقونة ICO', 'Icon, ICO'], sWin: ['النوافذ', 'Windows'], sShow: ['إظهار الكل', 'Show all'], sHide1: ['إخفاء البداية', 'Hide start'], sHide2: ['إخفاء الكل', 'Hide all'],
  sExist: ['الملفات الموجودة', 'Files that exist'], sAsk: ['سؤال', 'Ask'], sTemp: ['الفك إلى مجلد مؤقت، وحذفه بعد انتهاء البرنامج', 'Unpack to a temporary folder, delete it after'], sAdmin: ['طلب صلاحية المسؤول', 'Ask for administrator rights'], sShort: ['اختصار على سطح المكتب', 'Shortcut on the desktop'], sShortF: ['الاختصار إلى', 'Shortcut to'],
  needAfter: ['اختر الملف الذي يعمل بعد فك الضغط، لأن المجلد المؤقت يُحذف بعده', 'Choose what runs after, because the temporary folder is deleted then'], needShort: ['اختر الملف الذي يفتحه الاختصار', 'Choose the file that the shortcut opens'],
  extractT: ['فك الضغط في هذا المجلد', 'Extract into this folder'], extractToT: ['فك الضغط إلى مجلد تختاره', 'Extract into a folder you choose'], compressT: ['ضغط المحدد إلى ZIP أو 7z', 'Compress the selected items to ZIP or 7z'],
  j_extract: ['فك ضغط {0}', 'Extracting {0}'], j_compress: ['ضغط {0}', 'Compressing {0}'], extracted: ['تم فك ضغط {0}', '{0} extracted'], packed: ['تم إنشاء {0}', '{0} created'],
  packT: ['ضغط {0}', 'Compress {0}'], saveIn: ['الحفظ في', 'Save in'], password: ['كلمة السر', 'Password'], optional: ['اختيارية', 'Optional'], showPw: ['إظهار كلمة السر', 'Show the password'], pick: ['اختيار مجلد', 'Choose a folder'], archive: ['ملفات', 'Archive'],
  moreOpt: ['خيارات أكثر', 'More options'], lessOpt: ['خيارات أقل', 'Fewer options'], level: ['مستوى الضغط', 'Compression'], lvFast: ['سريع', 'Fast'], lvNormal: ['عادي', 'Normal'], lvSmall: ['أصغر حجم', 'Smallest'],
  pwNeed: ['الملف محمي بكلمة سر', 'This archive needs a password'], pwWrong: ['كلمة السر غير صحيحة، حاول مرة أخرى', 'Wrong password, try again'], goOnB: ['متابعة', 'Continue'],
  nFiles: ['الملفات: {0}', '{0} files'], nFile: ['ملف واحد', '1 file'], zipEmpty: ['لا يوجد شيء في الداخل', 'Nothing inside'], unpacked: ['بعد الفك', 'Unpacked'], protectedK: ['الحماية', 'Protection'], byPw: ['بكلمة سر', 'Password'],
  // questions
  q_conf: ['يوجد ملف بالاسم نفسه', 'A file with this name is already here'], q_confD: ['يوجد مجلد أو ملف مختلف بالاسم نفسه', 'A different kind of item has this name'],
  incoming: ['الملف القادم', 'Incoming file'], existing: ['الملف الموجود', 'Existing file'], newer: ['الأحدث', 'Newer'], larger: ['الأكبر', 'Larger'],
  replace: ['استبدال', 'Replace'], skip: ['تخطي', 'Skip'], both: ['الاحتفاظ بالاثنين', 'Keep both'], cancelOp: ['إلغاء العملية', 'Cancel operation'],
  applyAll: ['تطبيق على كل التعارضات التالية', 'Do this for all further conflicts'], q_err: ['تعذر إكمال هذا العنصر', 'This item could not be completed'],
  q_nobin: ['لا توجد سلة محذوفات لهذا العنصر', 'No Recycle Bin for this item'], q_nobinT: ['القرص بلا سلة محذوفات، أو أن العنصر أكبر من سعتها. الحذف النهائي لا يمكن التراجع عنه.', 'This drive has no Recycle Bin, or the item is too large for it. Deleting permanently can not be undone.'], keepIt: ['إبقاؤه', 'Keep it'], doRest: ['تطبيق على بقية العناصر', 'Do this for the rest'],
  retry: ['إعادة المحاولة', 'Try again'], skipAll: ['تخطي كل الأخطاء التالية', 'Skip all further errors'],
  q_space: ['المساحة لا تكفي', 'Not enough space'], q_spaceT: ['تحتاج العملية {0}، والمتاح {1}.', 'This needs {0}, and {1} is free.'], goOn: ['متابعة على أي حال', 'Continue anyway'],
  q_del: ['حذف {0} نهائياً؟', 'Permanently delete {0}?'], q_delT: ['لن يذهب إلى سلة المحذوفات، ولا يمكن التراجع عن ذلك.', 'It will not go to the Recycle Bin, and this can not be undone.'],
  q_exit: ['توجد عمليات لم تنتهِ', 'Some operations are not finished'], q_exitT: ['إغلاق البرنامج الآن يوقف النسخ أو النقل في منتصفه.', 'Closing now stops the copy or move halfway.'], exitNow: ['إغلاق البرنامج', 'Close anyway'], stay: ['البقاء', 'Stay'],
  // errors
  e_denied: ['لا توجد صلاحية', 'Access denied'], e_inuse: ['الملف مفتوح في برنامج آخر', 'The file is open in another program'], e_notfound: ['غير موجود', 'Not found'], e_nospace: ['لا توجد مساحة كافية', 'Not enough space'],
  e_exists: ['الاسم مستخدم', 'This name is already used'], e_notready: ['القرص غير جاهز', 'The drive is not ready'], e_badname: ['الاسم فيه رموز غير مسموحة', 'This name has characters that are not allowed'], e_reserved: ['ويندوز يحجز هذا الاسم', 'Windows reserves this name'],
  e_toolong: ['الاسم أو المسار أطول من المسموح', 'The name or path is too long'], e_toobig: ['الملف أكبر من حد هذا القرص (4 GB)', 'The file is over the 4 GB limit of this drive'], e_inside: ['لا يمكن وضع المجلد داخل نفسه', 'A folder can not go inside itself'],
  e_busy: ['انتظر انتهاء العمليات الجارية', 'Wait for the running operations to finish'], e_noundo: ['لا يوجد ما يمكن التراجع عنه', 'Nothing to undo'], e_noredo: ['لا يوجد ما يمكن إعادته', 'Nothing to redo'], e_notinbin: ['لم يعد في سلة المحذوفات', 'No longer in the Recycle Bin'],
  e_protected: ['مجلد أساسي لويندوز أو لحسابك، ولا يسمح البرنامج بحذفه أو نقله', 'Windows or your account needs this folder, so it can not be deleted or moved here'],
  e_nobin: ['لا يمكن نقله إلى سلة المحذوفات (قد يكون أكبر من سعتها أو على قرص بلا سلة)، فبقي في مكانه. لحذفه استخدم الحذف النهائي.', 'It can not go to the Recycle Bin (it may be too large, or the drive has no bin), so it was left in place. Use permanent delete instead.'],
  e_nooffice: ['المعاينة تحتاج برنامج Office المناسب على هذا الكمبيوتر', 'The preview needs the matching Office program on this computer'], e_previewfail: ['تعذر على Office فتح هذا الملف للمعاينة', 'Office could not open this file for the preview'], e_previewslow: ['استغرق Office وقتاً طويلاً، فتوقفت المعاينة', 'Office took too long, so the preview was stopped'],
  e_previewbig: ['الملف كبير على المعاينة', 'This file is too large to preview'], e_previewlocked: ['الملف محمي بكلمة سر', 'This file needs a password'],
  e_nosfx: ['هذه النسخة لا تستطيع عمل ملف يفك نفسه', 'This build can not make self-extracting files'], e_sfxbig: ['ويندوز لا يشغل ملف exe بحجم 4 GB أو أكثر', 'Windows does not start exe files of 4 GB or more'], e_badimage: ['الصورة غير مدعومة أو كبيرة جداً', 'This picture is not supported, or too large'], e_badicon: ['ليس ملف أيقونة ICO صالحاً', 'Not a valid ICO file'],
  e_notarchive: ['ليس ملفاً مضغوطاً يعرفه البرنامج', 'Not an archive that this program knows'], e_damaged: ['تالف أو ناقص', 'Damaged or incomplete'], e_needpw: ['الأسماء مخفية بكلمة سر', 'The names are hidden behind a password'], e_badpw: ['كلمة السر غير صحيحة', 'Wrong password'],
  e_novolume: ['جزء من الملف المضغوط غير موجود في المجلد', 'A part of this archive is missing from the folder'], e_unsupported: ['طريقة ضغط غير مدعومة', 'This compression method is not supported'], e_nomemory: ['يحتاج ذاكرة أكبر من المتاح', 'It needs more memory than is available'],
  e_escape: ['مرفوض: يحاول الكتابة خارج مجلد الفك', 'Refused: it tries to write outside the folder'], e_link: ['رابط، وتُترك الروابط لأسباب أمنية', 'A link; links are left out for safety'],
  e_clipboard: ['الحافظة مشغولة ببرنامج آخر', 'Another program is using the clipboard'], e_other: ['حدث خطأ', 'Something went wrong'],
  // settings
  general: ['عام', 'General'], keys: ['الاختصارات', 'Shortcuts'], about: ['حول', 'About'], lang: ['اللغة', 'Language'], theme: ['المظهر', 'Theme'], color: ['اللون', 'Colour'], blue: ['أزرق', 'Blue'], violet: ['بنفسجي', 'Violet'], copper: ['نحاسي', 'Copper'], graphite: ['رمادي داكن', 'Graphite'], light: ['فاتح', 'Light'], dark: ['داكن', 'Dark'], auto: ['حسب ويندوز', 'Same as Windows'],
  atStart: ['عند فتح البرنامج', 'When the program opens'], lastTabs: ['آخر التبويبات', 'The last tabs'], showExt: ['إظهار امتداد الملفات', 'Show file extensions'], askTrash: ['السؤال قبل الحذف إلى السلة', 'Ask before moving to the Recycle Bin'], foldersFirst: ['المجلدات أولاً', 'Folders first'], dirSize: ['حساب أحجام المجلدات في عمود الحجم', 'Show folder sizes in the Size column'],
  q_trash: ['حذف {0} إلى السلة؟', 'Move {0} to the Recycle Bin?'], pressKey: ['اضغط الاختصار الجديد', 'Press the new shortcut'], keyUsed: ['مستخدم في: {0}', 'Used by: {0}'], resetKeys: ['استعادة الاختصارات الأصلية', 'Restore the original shortcuts'], keyHint: ['اضغط على أي اختصار لتغييره، وEsc للإلغاء.', 'Click a shortcut to change it. Esc cancels.'],
  index: ['البحث السريع', 'Fast search'], indexT: ['يحفظ أسماء الملفات على هذا الكمبيوتر لتظهر النتائج فوراً', 'Keeps the names of files on this computer, so results appear at once'], ixReady: ['{0} جاهز، {1} ملف', '{0} ready, {1} files'], ixRead: ['{0} يُقرأ لأول مرة، {1} ملف حتى الآن', '{0} is being read for the first time, {1} files so far'],
  version: ['الإصدار {0}', 'Version {0}'], aboutT: ['مجموعة أدوات للملفات والنظام', 'A set of tools for files and the system'], openSrc: ['مكونات مفتوحة المصدر', 'Open source parts'],
  saveFail: ['تعذر حفظ الإعدادات', 'The settings could not be saved'], copied: ['تم النسخ', 'Copied'],
};
let L = 0;
export const setLang = l => { L = l === 'en' ? 1 : 0; document.documentElement.lang = L ? 'en' : 'ar'; document.documentElement.dir = L ? 'ltr' : 'rtl'; };
export const lang = () => (L ? 'en' : 'ar');
export const rtl = () => !L;
export function t(k, ...a) {
  const s = S[k]?.[L] ?? k;
  return a.length ? s.replace(/\{(\d)\}/g, (_, i) => a[i]) : s;
}
export const has = k => k in S;
export function count(n) {
  if (n === 1) return t('oneItem');
  if (n === 2) return t('twoItems');
  const h = n % 100;
  return t(h >= 3 && h <= 10 ? 'fewItems' : 'items', num(n));
}
/** After words such as «نسخ» and «حذف», where two items change their ending. */
export const countOf = n => (n === 2 && !L ? 'عنصرين' : count(n));
export const num = n => n.toLocaleString('en-US');
export const errText = f => { const k = 'e_' + (f?.code || 'other'); return has(k) && k !== 'e_other' ? t(k) : t('e_other') + (f?.detail || f?.message ? ': \u2068' + (f.detail || f.message) + '\u2069' : ''); };
export const allKeys = S;
