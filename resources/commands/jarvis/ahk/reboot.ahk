; Restart Jarvis: close the running copy and start it again from the app folder
; (this script lives in <app>\resources\commands\jarvis\ahk)
AppDir := A_ScriptDir . "\..\..\..\.."

Process, Close, jarvis-app.exe
Process, WaitClose, jarvis-app.exe, 5
Run, "%AppDir%\jarvis-app.exe", %AppDir%
