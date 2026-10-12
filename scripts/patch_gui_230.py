from pathlib import Path

# Fix GUI compile issues if they are still present.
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
if old in s:
    s = s.replace(old, new, 1)
elif new not in s:
    raise SystemExit('batch backup status fragment not found')

old = 'post_batch_status(hwnd, row_index, 1, format!(if backup_only { "Backup [{}/{}]" } else { "Обновляется [{}/{}]" }, n, total));'
new = 'post_batch_status(hwnd, row_index, 1, if backup_only { format!("Backup [{}/{}]", n, total) } else { format!("Обновляется [{}/{}]", n, total) });'
if old in s:
    s = s.replace(old, new, 1)
elif new not in s:
    raise SystemExit('batch progress format fragment not found')

p.write_text(s, encoding='utf-8')

# Keep documentation aligned with backup-only behavior: no process/RDP interruption.
p = Path('README.md')
s = p.read_text(encoding='utf-8-sig')
s = s.replace(
    '- Перед обновлением и резервным копированием завершаются процессы Jupiter и отключаются остальные RDP-сессии.',
    '- Перед обычным обновлением завершаются процессы Jupiter и отключаются остальные RDP-сессии; в режиме «Только бэкап» процессы и RDP-сессии не трогаются.'
)
s = s.replace(
    '2. отключает остальные RDP-сессии и останавливает процессы Jupiter так же, как перед обновлением;\n3. создаёт backup `BIN`, `PROJECT`, `config`;\n4. повторно открывает ZIP и полностью проверяет структуру и чтение содержимого;\n5. при включённой опции удаления удаляет предыдущие backup JPatch2;\n6. **не распаковывает патч и не изменяет `LAST_UPDATE`**.',
    '2. **не останавливает процессы Jupiter и не отключает RDP-сессии**;\n3. создаёт backup `BIN`, `PROJECT`, `config`;\n4. повторно открывает ZIP и полностью проверяет структуру и чтение содержимого;\n5. при включённой опции удаления удаляет предыдущие backup JPatch2;\n6. **не распаковывает патч и не изменяет `LAST_UPDATE`**.'
)
p.write_text(s, encoding='utf-8')

p = Path('CHANGELOG.md')
s = p.read_text(encoding='utf-8-sig')
s = s.replace(
    '- В режиме «Только бэкап» JPatch2 останавливает процессы Jupiter и отключает остальные RDP-сессии по тем же правилам, что и перед обновлением, затем создаёт и полностью проверяет резервную копию.',
    '- В режиме «Только бэкап» JPatch2 не останавливает процессы Jupiter и не отключает RDP-сессии; резервная копия создаётся и проверяется при работающей системе.'
)
p.write_text(s, encoding='utf-8')

print('GUI compile fixes and backup-only documentation applied')
