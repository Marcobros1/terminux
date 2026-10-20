@echo off
rem  amiguito - companero virtual de escritorio
rem  Doble clic para abrirlo. Se oculta/muestra con Ctrl+Shift+A.
cd /d "%~dp0"
where pythonw >nul 2>nul
if %errorlevel%==0 (
    start "" pythonw "%~dp0amiguito.py"
) else (
    start "" python "%~dp0amiguito.py"
)
