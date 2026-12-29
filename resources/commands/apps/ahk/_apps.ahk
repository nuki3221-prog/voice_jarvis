
; Programs are looked up in the Start menu, so there are no paths of this or that PC here

; path for Run, empty if there is no such program.
; names: possible names separated by |, the first one found wins
FindApp(names) {
    apps := ComObjCreate("Shell.Application").NameSpace("shell:AppsFolder").Items
    Loop, Parse, names, |
    {
        wanted := A_LoopField
        best := ""
        for item in apps
        {
            name := item.Name
            ; whole words: Paint is not Substance Painter
            if (!RegExMatch(name, "i)(^|\W)\Q" wanted "\E(\W|$)") || RegExMatch(name, "i)uninstall|удал|деинстал|readme|help|website"))
                continue
            ; the shortest name is the program itself, not "Program - safe mode"
            if (best = "" || StrLen(name) < StrLen(best))
            {
                best := name
                path := item.Path
            }
        }
        ; games are links like steam://rungameid/945360
        if (best != "")
            return InStr(path, "://") ? path : "shell:AppsFolder\" path
    }
    return ""
}

IsRunning(exe) {
    Process, Exist, %exe%
    return ErrorLevel
}

; a short message in the corner of the screen
Notify(text) {
    Gui, Notify:New, +AlwaysOnTop -Caption +ToolWindow +E0x08000000 +E0x20
    Gui, Notify:Color, 101820
    Gui, Notify:Font, s18 cFFFFFF, Segoe UI
    Gui, Notify:Margin, 28, 18
    Gui, Notify:Add, Text, Center, %text%
    Gui, Notify:Show, NoActivate Hide
    Gui, Notify:+LastFound
    WinGetPos,,, width, height
    SysGet, area, MonitorWorkArea
    x := areaRight - width - 24
    y := areaBottom - height - 24
    Gui, Notify:Show, NoActivate x%x% y%y%
    Sleep, 4500
    Gui, Notify:Destroy
}

; the same from a script that must end at once: the assistant waits for its exit code
NotifyLater(text) {
    if (DryRun("notify " text))
        return
    script := RegExReplace(A_LineFile, "[^\\]+$") "App.ahk"
    text := StrReplace(text, """", "'")
    Run, "%A_AhkPath%" "%script%" say "%text%",, UseErrorLevel
}

; JARVIS_DRY_RUN = a file: the action is written there instead of being done. For the checks
DryRun(action) {
    EnvGet, log, JARVIS_DRY_RUN
    if (log = "")
        return false
    FileAppend, %action%`n, %log%, UTF-8-RAW
    return true
}

; text inside a link
Encode(text) {
    size := StrPut(text, "UTF-8")
    VarSetCapacity(bytes, size)
    StrPut(text, &bytes, "UTF-8")
    result := ""
    Loop, % size - 1
    {
        code := NumGet(bytes, A_Index - 1, "UChar")
        if (code >= 0x30 && code <= 0x39 || code >= 0x61 && code <= 0x7A || code >= 0x41 && code <= 0x5A)
            result .= Chr(code)
        else
            result .= Format("%{:02X}", code)
    }
    return result
}

; a task said by voice, as it is written for a neural network
Dictated(task) {
    StringUpper, first, % SubStr(task, 1, 1)
    return first SubStr(task, 2)
}
