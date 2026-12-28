#NoEnv
#NoTrayIcon
#SingleInstance Force
SetWorkingDir %A_ScriptDir%

#Include %A_ScriptDir%\..\..\apps\ahk\_apps.ahk

; argument: headphones, speakers (the big ones) or small: makes this device the default one.
;           setup: a window that tells which device is which. list <file>: writes the devices to a file
; Exit code: 0 done, 2 there is no such device now, 3 it is not chosen yet, 4 Windows did not switch
;
; The choice is kept in audio_outputs.ini next to the settings of the assistant: the id of the device and its name.
; Headphones and speakers that are not chosen are looked for by their kind, as before
wanted = %1%
global root := "SOFTWARE\Microsoft\Windows\CurrentVersion\MMDevices\Audio\Render"
global store := A_AppData "\com.priler.jarvis\audio_outputs.ini"
EnvGet, other, JARVIS_AUDIO_OUTPUTS   ; another file, for the checks
if (other != "")
    store := other
SetRegView, 64
devices := Devices()

if (wanted = "list")
{
    out = %2%
    for i, d in devices
        FileAppend, % d.id "`t" (d.on ? "on" : "off") "`t" d.form "`t" d.name "`n", %out%, UTF-8-RAW
    ExitApp
}
if (wanted = "setup")
{
    Setup(devices)
    return
}
if wanted not in headphones,speakers,small
    ExitApp, 1

titles := {headphones: "Наушники", speakers: "Большие колонки", small: "Маленькие колонки"}
title := titles[wanted]
IniRead, chosen, %store%, %wanted%, id, %A_Space%
IniRead, chosenName, %store%, %wanted%, name, %A_Space%
found := ""
if (chosen != "")
{
    for i, d in devices
        if (d.id = chosen)
            found := d
    ; a device gets a new id after another USB port or a new driver, but its name stays
    if (!IsObject(found) || !found.on)
        for i, d in devices
            if (d.on && d.name = chosenName)
                found := d
    if (!IsObject(found) || !found.on)
    {
        NotifyLater(title " не подключены: " chosenName)
        ExitApp, 2
    }
}
else if (wanted = "small")
{
    NotifyLater("Маленькие колонки ещё не выбраны. Скажите: настрой аудиовыходы")
    ExitApp, 3
}
else
{
    IniRead, small, %store%, small, id, %A_Space%
    for i, d in devices
    {
        if (!d.on || d.id = small)
            continue
        if (wanted = "headphones" ? d.head : (d.form = 1 && !d.head))
        {
            found := d
            break
        }
    }
    if (!IsObject(found))
    {
        NotifyLater(wanted = "headphones" ? "Наушники не найдены" : "Колонки не найдены")
        ExitApp, 2
    }
}

if (DryRun("output " wanted " " found.id " " found.name))
    ExitApp
MakeDefault(found.id)
if (Current() != found.id)
{
    NotifyLater("Windows не переключила звук на " found.name)
    ExitApp, 4
}
NotifyLater("Звук: " title ", " found.name)
ExitApp

Devices() {
    list := []
    Loop, Reg, HKEY_LOCAL_MACHINE\%root%, K
    {
        guid := A_LoopRegName
        RegRead, state, HKEY_LOCAL_MACHINE\%root%\%guid%, DeviceState
        props := root "\" guid "\Properties"
        RegRead, form, HKEY_LOCAL_MACHINE\%props%, {1da5d803-d492-4edd-8c23-e0c0ffee7f0e}`,0
        RegRead, kind, HKEY_LOCAL_MACHINE\%props%, {a45c254e-df1c-4efd-8020-67d146a850e0}`,2
        RegRead, card, HKEY_LOCAL_MACHINE\%props%, {b3f8fa53-0004-438e-9003-51a46e139bfc}`,6
        if (kind = "")
            continue
        name := card = "" ? kind : kind " (" card ")"
        ; 1 - speakers, 3 - headphones, 5 - headset
        head := form = 3 || form = 5 || RegExMatch(kind, "i)наушник|headphone|headset|гарнитур")
        list.Push({id: guid, on: state = 1, form: form, name: name, head: head})
    }
    return list
}

; IPolicyConfig::SetDefaultEndpoint, the same as the choice in the sound settings
MakeDefault(guid) {
    policy := ComObjCreate("{870af99c-171d-4f9e-af0d-e63df40c2bc9}", "{f8679f50-850a-41cf-9c72-430f290290c8}")
    id := "{0.0.0.00000000}." guid
    Loop, 3
        DllCall(NumGet(NumGet(policy + 0) + 13 * A_PtrSize), "Ptr", policy, "WStr", id, "UInt", A_Index - 1)
    ObjRelease(policy)
}

; the device in use now
Current() {
    all := ComObjCreate("{BCDE0395-E52F-467C-8E3D-C4579291692E}", "{A95664D2-9614-4F35-A746-DE8DB63617E6}")
    DllCall(NumGet(NumGet(all + 0) + 4 * A_PtrSize), "Ptr", all, "UInt", 0, "UInt", 1, "Ptr*", device)
    DllCall(NumGet(NumGet(device + 0) + 5 * A_PtrSize), "Ptr", device, "Ptr*", text)
    id := StrGet(text, "UTF-16")
    DllCall("ole32\CoTaskMemFree", "Ptr", text)
    ObjRelease(device)
    ObjRelease(all)
    return SubStr(id, InStr(id, "}.") + 2)
}

Setup(devices) {
    global Pick1, Pick2, Pick3, shown, targets
    targets := ["headphones", "small", "speakers"], shown := []
    names := "не выбрано"
    ; what is connected goes first
    for step, on in [true, false]
        for i, d in devices
            if (d.on = on)
                shown.Push(d), names .= "|" d.name (d.on ? "" : "  [не подключено]")
    Gui, Font, s10, Segoe UI
    Gui, Add, Text, w560, Выберите, какое устройство чем считать. «Проверить» на секунду включит в нём короткий сигнал и вернёт звук обратно.
    for i, title in ["Наушники", "Маленькие колонки", "Большие колонки (проектор, кино)"]
    {
        target := targets[i], choice := 1
        IniRead, id, %store%, %target%, id, %A_Space%
        for n, d in shown
            if (d.id = id)
                choice := n + 1
        Gui, Add, Text, xm y+14, %title%
        Gui, Add, DropDownList, xm w440 vPick%i% AltSubmit Choose%choice%, %names%
        Gui, Add, Button, x+8 yp-1 w110 gTry%i%, Проверить
    }
    Gui, Add, Button, xm y+20 w120 Default gSave, Сохранить
    Gui, Add, Button, x+8 w120 gGuiClose, Отмена
    Gui, Show,, Джарвис: куда выводить звук
}

Try1:
Try2:
Try3:
    Gui, Submit, NoHide
    n := SubStr(A_ThisLabel, 4)
    d := shown[Pick%n% - 1]
    if (!IsObject(d) || !d.on)
    {
        MsgBox, 48, Джарвис, Это устройство сейчас не подключено.
        return
    }
    before := Current()
    MakeDefault(d.id)
    Sleep, 300
    SoundPlay, %A_WinDir%\Media\Windows Notify Calendar.wav, Wait
    MakeDefault(before)
return

Save:
    Gui, Submit, NoHide
    if (Pick1 > 1 && (Pick1 = Pick2 || Pick1 = Pick3) || Pick2 > 1 && Pick2 = Pick3)
    {
        MsgBox, 48, Джарвис, Одно устройство выбрано дважды.
        return
    }
    ; UTF-16, otherwise Russian names are lost
    SplitPath, store,, folder
    FileCreateDir, %folder%
    if (!FileExist(store))
        FileAppend,, %store%, UTF-16
    Loop, 3
    {
        target := targets[A_Index], d := shown[Pick%A_Index% - 1]
        IniDelete, %store%, %target%
        if (IsObject(d))
        {
            IniWrite, % d.id, %store%, %target%, id
            IniWrite, % d.name, %store%, %target%, name
        }
    }
    ExitApp

GuiClose:
GuiEscape:
    ExitApp
