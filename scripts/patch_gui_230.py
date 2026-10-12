from pathlib import Path

p = Path('src/gui_v4.rs')
s = p.read_text(encoding='utf-8-sig')

old = '''        set_text(BATCH_ACTION_STATUS, if batch_delete_backups_checked() {
            &format!("Готово к backup: {} из {}. Предыдущие\\r\\nbackup будут удалены после проверки новых.", selected, total)
        } else {
            &format!("Готово к backup. Выбрано установок: {} из {}.", selected, total)
        });'''
new = '''        let backup_status = if batch_delete_backups_checked() {
            format!("Готово к backup: {} из {}. Предыдущие\\r\\nbackup будут удалены после проверки новых.", selected, total)
        } else {
            format!("Готово к backup. Выбрано установок: {} из {}.", selected, total)
        };
        set_text(BATCH_ACTION_STATUS, &backup_status);'''
if old not in s:
    raise SystemExit('batch backup status fragment not found')
s = s.replace(old, new, 1)

old = 'post_batch_status(hwnd, row_index, 1, format!(if backup_only { "Backup [{}/{}]" } else { "Обновляется [{}/{}]" }, n, total));'
new = 'post_batch_status(hwnd, row_index, 1, if backup_only { format!("Backup [{}/{}]", n, total) } else { format!("Обновляется [{}/{}]", n, total) });'
if old not in s:
    raise SystemExit('batch progress format fragment not found')
s = s.replace(old, new, 1)

p.write_text(s, encoding='utf-8')
print('gui_v4.rs compile fixes applied')
