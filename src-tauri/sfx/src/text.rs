//! Words, in Arabic when Windows is in Arabic.
use std::sync::OnceLock;
use windows::Win32::Globalization::GetUserDefaultUILanguage;

pub fn arabic() -> bool {
    static A: OnceLock<bool> = OnceLock::new();
    *A.get_or_init(|| match std::env::var("SFX_LANG").as_deref() {
        Ok("ar") => true,
        Ok("en") => false,
        _ => unsafe { GetUserDefaultUILanguage() & 0x3ff == 1 },
    })
}
pub fn t(k: &str) -> &'static str {
    let (a, e) = match k {
        "folder" => ("مجلد الوجهة", "Destination folder"),
        "browse" => ("استعراض…", "Browse…"),
        "extract" => ("فك الضغط", "Extract"),
        "install" => ("تثبيت", "Install"),
        "run" => ("تشغيل", "Run"),
        "cancel" => ("إلغاء", "Cancel"),
        "close" => ("إغلاق", "Close"),
        "open" => ("فتح المجلد", "Open folder"),
        "password" => ("كلمة السر", "Password"),
        "wrongpw" => ("كلمة السر غير صحيحة", "Wrong password"),
        "done" => ("اكتمل فك الضغط", "Finished"),
        "before" => ("بانتظار انتهاء", "Waiting for"),
        "after" => ("يعمل الآن", "Running"),
        "stopq" => ("هل تريد إيقاف العملية؟", "Stop the extraction?"),
        "stopt" => ("ستُحذف الملفات التي فُكت حتى الآن.", "The files extracted so far will be removed."),
        "stop" => ("إيقاف", "Stop"),
        "goon" => ("متابعة", "Continue"),
        "existsq" => ("يوجد ملف بنفس الاسم", "A file with this name already exists"),
        "old" => ("الموجود", "Existing"),
        "new" => ("الجديد", "New"),
        "replace" => ("استبدال", "Replace"),
        "skip" => ("تخطي", "Skip"),
        "retry" => ("إعادة المحاولة", "Try again"),
        "all" => ("تطبيق على كل الملفات", "Do this for all files"),
        "failq" => ("تعذر حفظ ملف", "A file could not be saved"),
        "dirq" => ("لا يمكن استخدام هذا المجلد", "This folder can not be used"),
        "denied" => ("لا توجد صلاحية للكتابة هنا. اختر مجلداً آخر.", "There is no permission to write here. Choose another folder."),
        "badpath" => ("اكتب مسار مجلد كاملاً، مثل C:\\Folder", "Type the full path of a folder, such as C:\\Folder"),
        "spaceq" => ("المساحة لا تكفي", "Not enough free space"),
        "damaged" => ("هذا الملف تالف أو لم يكتمل تنزيله", "This file is damaged, or its download is not complete"),
        "beforeq" => ("لم ينجح البرنامج الذي يعمل قبل فك الضغط، فتوقفت العملية", "The program that runs first did not succeed, so nothing was extracted"),
        "afterq" => ("اكتمل فك الضغط، ولكن تعذر تشغيل الملف", "Everything was extracted, but the file could not be started"),
        "missq" => ("لم تُحفظ بعض الملفات", "Some files were not saved"),
        _ => ("", ""),
    };
    if arabic() { a } else { e }
}
