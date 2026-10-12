use crate::logging::Logger;
use chrono::{Duration, Local};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use zip::write::FileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

const CP866: [char; 128] = [
'А','Б','В','Г','Д','Е','Ж','З','И','Й','К','Л','М','Н','О','П','Р','С','Т','У','Ф','Х','Ц','Ч','Ш','Щ','Ъ','Ы','Ь','Э','Ю','Я',
'а','б','в','г','д','е','ж','з','и','й','к','л','м','н','о','п','░','▒','▓','│','┤','╡','╢','╖','╕','╣','║','╗','╝','╜','╛','┐',
'└','┴','┬','├','─','┼','╞','╟','╚','╔','╩','╦','╠','═','╬','╧','╨','╤','╥','╙','╘','╒','╓','╫','╪','┘','┌','█','▄','▌','▐','▀',
'р','с','т','у','ф','х','ц','ч','ш','щ','ъ','ы','ь','э','ю','я','Ё','ё','Є','є','Ї','ї','Ў','ў','°','∙','·','√','№','¤','■',' '
];

pub fn decode_zip_name(raw: &[u8]) -> String {
    if let Ok(s) = std::str::from_utf8(raw) { return s.to_string(); }
    let mut out = String::with_capacity(raw.len());
    for &b in raw {
        if b < 0x80 { out.push(b as char); } else { out.push(CP866[(b - 0x80) as usize]); }
    }
    out
}

fn safe_relative(name: &str) -> Result<PathBuf, String> {
    let normalized = name.replace('\\', "/");
    let p = Path::new(&normalized);
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            Component::Normal(x) => out.push(x),
            Component::CurDir => {},
            _ => return Err(format!("Небезопасный путь внутри ZIP: {}", name)),
        }
    }
    if out.as_os_str().is_empty() { return Err("Пустое имя записи ZIP".to_string()); }
    Ok(out)
}

pub fn validate_patch(path: &Path) -> Result<usize, String> {
    let f = File::open(path).map_err(|e| format!("Не удалось открыть архив обновления {}: {}", path.display(), e))?;
    let mut zip = ZipArchive::new(f).map_err(|e| format!("Архив обновления поврежден: {}", e))?;
    if zip.len() == 0 { return Err("Архив обновления пуст".to_string()); }
    for i in 0..zip.len() {
        let file = zip.by_index(i).map_err(|e| format!("Ошибка чтения ZIP: {}", e))?;
        let name = decode_zip_name(file.name_raw());
        let _ = safe_relative(&name)?;
    }
    Ok(zip.len())
}

pub fn check_rw_access(target: &Path, logger: &Arc<Logger>) -> Result<(), String> {
    logger.info("Проверка доступа к файлам BIN / PROJECT / config");
    for root in ["BIN", "PROJECT", "config"] {
        check_tree_rw(&target.join(root))?;
    }
    logger.info("Проверка доступа: OK");
    Ok(())
}

fn check_tree_rw(path: &Path) -> Result<(), String> {
    for entry in fs::read_dir(path).map_err(|e| format!("{}: {}", path.display(), e))? {
        let entry = entry.map_err(|e| e.to_string())?;
        let p = entry.path();
        let ft = entry.file_type().map_err(|e| format!("{}: {}", p.display(), e))?;
        if ft.is_dir() { check_tree_rw(&p)?; }
        else if ft.is_file() {
            OpenOptions::new().read(true).write(true).open(&p)
                .map_err(|e| format!("Нет доступа на чтение/запись к {}: {}", p.display(), e))?;
        }
    }
    Ok(())
}

pub fn backup_path(target: &Path) -> PathBuf {
    let delete_after = (Local::now().date_naive() + Duration::days(14)).format("%Y-%m-%d");
    target.join(format!("Jupiter - удалить после {}.zip", delete_after))
}

fn is_jpatch_backup(path: &Path) -> bool {
    if !path.is_file() { return false; }
    let Some(name) = path.file_name().and_then(|v| v.to_str()) else { return false; };
    let lower = name.to_lowercase();
    lower.starts_with("jupiter - удалить после ") && lower.ends_with(".zip")
}

pub fn delete_previous_backups(target: &Path, keep: &Path, logger: &Arc<Logger>) -> Result<usize, String> {
    logger.info("Удаление предыдущих резервных копий JPatch2");
    let mut deleted = 0usize;
    for entry in fs::read_dir(target).map_err(|e| format!("Не удалось прочитать каталог {}: {}", target.display(), e))? {
        let entry = entry.map_err(|e| format!("Ошибка чтения каталога {}: {}", target.display(), e))?;
        let path = entry.path();
        if path == keep || !is_jpatch_backup(&path) { continue; }
        fs::remove_file(&path).map_err(|e| format!("Не удалось удалить предыдущий backup {}: {}", path.display(), e))?;
        deleted += 1;
        logger.info(format!("Удалён предыдущий backup: {}", path.display()));
    }
    logger.info(format!("Удалено предыдущих backup: {}", deleted));
    Ok(deleted)
}

pub fn create_backup(target: &Path, output: &Path, logger: &Arc<Logger>) -> Result<(), String> {
    logger.info(format!("Создание резервной копии: {}", output.display()));
    if output.exists() {
        logger.warn("Архив резервной копии с таким именем уже существует и будет заменен");
        fs::remove_file(output).map_err(|e| format!("Не удалось заменить старый backup: {}", e))?;
    }

    let file = File::create(output).map_err(|e| format!("Не удалось создать backup {}: {}", output.display(), e))?;
    let mut zip = ZipWriter::new(file);
    let opt = FileOptions::default().compression_method(CompressionMethod::Deflated);

    for root in ["BIN", "PROJECT", "config"] {
        add_tree(&mut zip, target, &target.join(root), opt)?;
    }
    zip.finish().map_err(|e| format!("Ошибка завершения ZIP backup: {}", e))?;
    logger.info("Резервная копия создана");
    Ok(())
}

fn add_tree(zip: &mut ZipWriter<File>, base: &Path, path: &Path, opt: FileOptions) -> Result<(), String> {
    let rel = path.strip_prefix(base).map_err(|e| e.to_string())?;
    let name = rel.to_string_lossy().replace('\\', "/");
    if path.is_dir() {
        let dir_name = format!("{}/", name.trim_end_matches('/'));
        zip.add_directory(dir_name, opt).map_err(|e| e.to_string())?;
        for entry in fs::read_dir(path).map_err(|e| format!("{}: {}", path.display(), e))? {
            let p = entry.map_err(|e| e.to_string())?.path();
            add_tree(zip, base, &p, opt)?;
        }
    } else if path.is_file() {
        zip.start_file(name, opt).map_err(|e| e.to_string())?;
        let mut src = File::open(path).map_err(|e| format!("{}: {}", path.display(), e))?;
        io::copy(&mut src, zip).map_err(|e| format!("{}: {}", path.display(), e))?;
    }
    Ok(())
}

pub fn verify_backup(path: &Path, logger: &Arc<Logger>) -> Result<(), String> {
    logger.info("Проверка резервной копии");
    if !path.is_file() { return Err("Файл backup не создан".to_string()); }
    let len = fs::metadata(path).map_err(|e| e.to_string())?.len();
    if len == 0 { return Err("Файл backup имеет нулевой размер".to_string()); }

    let f = File::open(path).map_err(|e| e.to_string())?;
    let mut zip = ZipArchive::new(f).map_err(|e| format!("Backup ZIP не открывается: {}", e))?;
    let mut roots = [false; 3];
    for i in 0..zip.len() {
        let mut file = zip.by_index(i).map_err(|e| format!("Ошибка чтения backup: {}", e))?;
        let name = decode_zip_name(file.name_raw()).replace('\\', "/");
        if name == "BIN/" || name.starts_with("BIN/") { roots[0] = true; }
        if name == "PROJECT/" || name.starts_with("PROJECT/") { roots[1] = true; }
        if name == "config/" || name.starts_with("config/") { roots[2] = true; }
        if !file.is_dir() {
            io::copy(&mut file, &mut io::sink()).map_err(|e| format!("Ошибка CRC/чтения {}: {}", name, e))?;
        }
    }
    if !roots[0] || !roots[1] || !roots[2] {
        return Err("Backup не содержит BIN / PROJECT / config".to_string());
    }
    logger.info(format!("Проверка backup: OK ({} байт)", len));
    Ok(())
}

pub fn extract_patch(path: &Path, target: &Path, logger: &Arc<Logger>) -> Result<usize, String> {
    logger.info("Распаковка обновления");
    let f = File::open(path).map_err(|e| e.to_string())?;
    let mut zip = ZipArchive::new(f).map_err(|e| format!("Не удалось открыть ZIP: {}", e))?;
    let mut extracted = 0usize;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(|e| format!("ZIP entry {}: {}", i, e))?;
        let decoded = decode_zip_name(entry.name_raw());
        let rel = safe_relative(&decoded)?;
        let out = target.join(rel);
        if entry.is_dir() || decoded.ends_with('/') || decoded.ends_with('\\') {
            fs::create_dir_all(&out).map_err(|e| format!("{}: {}", out.display(), e))?;
        } else {
            if let Some(parent) = out.parent() { fs::create_dir_all(parent).map_err(|e| format!("{}: {}", parent.display(), e))?; }
            let mut dst = File::create(&out).map_err(|e| format!("{}: {}", out.display(), e))?;
            io::copy(&mut entry, &mut dst).map_err(|e| format!("{}: {}", out.display(), e))?;
            dst.flush().map_err(|e| e.to_string())?;
            extracted += 1;
        }
    }
    logger.info(format!("Распаковано файлов: {}", extracted));
    Ok(extracted)
}
