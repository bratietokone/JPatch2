from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
path = ROOT / "src" / "updater.rs"
text = path.read_text(encoding="utf-8")

old_helper = '''fn create_and_verify_backup(\n    target: &Path,\n    delete_previous: bool,\n    logger: &Arc<Logger>,\n) -> Result<PathBuf, String> {\n    let backup = zip_util::backup_path(target);\n    zip_util::create_backup(target, &backup, logger)?;\n    if let Err(e) = zip_util::verify_backup(&backup, logger) {\n        logger.error(format!("Резервная копия не прошла проверку: {}", e));\n        return Err(\n            "Операция отменена: резервная копия не прошла обязательную проверку".to_string(),\n        );\n    }\n    if delete_previous {\n        zip_util::delete_previous_backups(target, &backup, logger)?;\n    }\n    Ok(backup)\n}\n'''
new_helper = '''fn create_and_verify_backup_core(\n    target: &Path,\n    logger: &Arc<Logger>,\n) -> Result<PathBuf, String> {\n    let backup = zip_util::backup_path(target);\n    zip_util::create_backup(target, &backup, logger)?;\n    if let Err(e) = zip_util::verify_backup(&backup, logger) {\n        logger.error(format!("Резервная копия не прошла проверку: {}", e));\n        return Err(\n            "Операция отменена: резервная копия не прошла обязательную проверку".to_string(),\n        );\n    }\n    Ok(backup)\n}\n\nfn create_and_verify_backup(\n    target: &Path,\n    delete_previous: bool,\n    logger: &Arc<Logger>,\n) -> Result<PathBuf, String> {\n    let backup = create_and_verify_backup_core(target, logger)?;\n    if delete_previous {\n        zip_util::delete_previous_backups(target, &backup, logger)?;\n    }\n    Ok(backup)\n}\n'''
if old_helper not in text:
    raise RuntimeError("backup helper pattern not found")
text = text.replace(old_helper, new_helper, 1)

old_update = '''        logger.info("Создание и проверка резервной копии до остановки процессов Jupiter");\n        let backup = create_and_verify_backup(&target, opt.delete_previous_backups, logger)?;\n        retry_state.verified_backup = Some(backup);\n        logger.info("Резервная копия проверена. Подготовка к установке патча");\n'''
new_update = '''        logger.info("Создание и проверка резервной копии до остановки процессов Jupiter");\n        let backup = create_and_verify_backup_core(&target, logger)?;\n        retry_state.verified_backup = Some(backup.clone());\n        if opt.delete_previous_backups {\n            zip_util::delete_previous_backups(&target, &backup, logger)?;\n        }\n        logger.info("Резервная копия проверена. Подготовка к установке патча");\n'''
if old_update not in text:
    raise RuntimeError("update backup block not found")
text = text.replace(old_update, new_update, 1)
path.write_text(text, encoding="utf-8")
print("verified backup state timing fixed")
