$ErrorActionPreference = 'Stop'

$main = Get-Content 'src/main.rs' -Raw
$main = $main.Replace(
    'use winapi::um::wincon::{AllocConsole, AttachConsole, SetConsoleCP, SetConsoleOutputCP, ATTACH_PARENT_PROCESS};',
    'use winapi::um::wincon::{AttachConsole, SetConsoleCP, SetConsoleOutputCP, ATTACH_PARENT_PROCESS};'
)
$main = $main.Replace(
@'
        if AttachConsole(ATTACH_PARENT_PROCESS) == 0 {
            let _ = AllocConsole();
        }

'@,
@'
        let _ = AttachConsole(ATTACH_PARENT_PROCESS);

'@
)
Set-Content 'src/main.rs' -Value $main -Encoding UTF8

$gui = Get-Content 'src/gui_v4.rs' -Raw
$gui = $gui.Replace('ID_DIALOG_OK => DestroyWindow(hwnd),', 'ID_DIALOG_OK => { DestroyWindow(hwnd); }')
$gui = $gui.Replace('outer_size_for_client(s(900), s(650))', 'outer_size_for_client(s(900), s(660))')
$gui = $gui.Replace('scale_for_dpi(650, dpi)', 'scale_for_dpi(660, dpi)')
Set-Content 'src/gui_v4.rs' -Value $gui -Encoding UTF8
