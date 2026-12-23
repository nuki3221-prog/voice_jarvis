<script lang="ts">
    import { onMount, onDestroy } from "svelte"
    import { invoke } from "@tauri-apps/api/core"
    import { open } from "@tauri-apps/plugin-dialog"
    import { setInterval, clearInterval } from "worker-timers"
    import { Alert, Button, Input, InputWrapper, Space, Switch, Text } from "@svelteuidev/core"

    import { isJarvisRunning, translations, translate } from "@/stores"

    $: t = (key: string) => translate($translations, key)

    interface TelegramInfo {
        enabled: boolean
        has_token: boolean
        linked: boolean
        pairing_code: string
        state: "off" | "connecting" | "online" | "conflict" | "invalid_token"
        username: string
        panel_enabled: boolean
        panel: "off" | "starting" | "online" | "no_cloudflared" | "rate_limited"
    }

    let info: TelegramInfo | null = null
    let token = ""
    let error = ""
    let timer: number

    // the bot lives in the assistant process: its last state means nothing after it is closed
    $: state = !info?.enabled ? "off"
        : !$isJarvisRunning ? "not-running"
        : info.state === "off" ? "connecting"
        : info.state.replace("_", "-")

    // the panel works only together with the bot
    $: panel = state !== "online" ? "off"
        : info?.panel === "off" ? "starting"
        : info?.panel.replace("_", "-")

    async function refresh() {
        info = await invoke<TelegramInfo>("telegram_info")
    }

    // every change is applied at once, without the common Save button
    async function change(command: string, args: Record<string, unknown>, errorKey = "telegram-error-save") {
        error = ""
        try {
            await invoke(command, args)
            return true
        } catch (err) {
            console.error(`${command} failed:`, err)
            error = errorKey
            return false
        } finally {
            await refresh()
        }
    }

    async function saveToken() {
        if (await change("telegram_set_token", { token }, "telegram-error-token")) {
            token = ""
        }
    }

    async function importOld() {
        const path = await open({ filters: [{ name: "config.json", extensions: ["json"] }] })
        if (typeof path === "string") {
            await change("telegram_import", { path }, "telegram-error-import")
        }
    }

    onMount(() => {
        refresh()
        timer = setInterval(refresh, 2000)
    })
    onDestroy(() => clearInterval(timer))
</script>

{#if info}
    <Text size="sm" color="gray">{t("telegram-desc")}</Text>
    <Space h="md" />

    {#if error}
        <Alert color="orange" variant="outline">{t(error)}</Alert>
        <Space h="md" />
    {/if}

    <InputWrapper label={t("telegram-token")} description={t("telegram-token-desc")}>
        <Input
            type="password"
            placeholder={info.has_token ? t("telegram-token-saved") : "123456789:AA..."}
            variant="filled"
            autocomplete="off"
            bind:value={token}
        />
    </InputWrapper>
    <Space h="xs" />
    <div class="buttons">
        <Button color="gray" size="xs" on:click={saveToken} disabled={!token.trim()}>
            {t("telegram-token-save")}
        </Button>
        <Button color="gray" size="xs" variant="outline" on:click={importOld}>
            {t("telegram-import")}
        </Button>
    </div>

    {#if info.has_token}
        <Space h="xl" />
        {#key info.enabled}
            <Switch
                label={info.enabled ? t("telegram-enabled") : t("telegram-disabled")}
                checked={info.enabled}
                on:change={() => change("telegram_set_enabled", { enabled: !info?.enabled })}
            />
        {/key}
        <Space h="xs" />
        <Text size="sm" color={state === "online" ? "green" : "gray"}>
            {t(`telegram-state-${state}`)}{state === "online" ? `: @${info.username}` : ""}
        </Text>
        {#if !info.enabled}
            <Text size="sm" color="gray">{t("telegram-one-bot")}</Text>
        {/if}

        <Space h="xl" />
        {#if info.linked}
            <Text size="sm">{t("telegram-linked")}</Text>
            <Space h="xs" />
            <Button color="gray" size="xs" variant="outline" on:click={() => change("telegram_unlink", {})}>
                {t("telegram-unlink")}
            </Button>
        {:else}
            <Text size="sm">{t("telegram-code")}</Text>
            <div class="code">{info.pairing_code}</div>
            <Text size="sm" color="gray">{t("telegram-code-desc")}</Text>
        {/if}

        <Space h="xl" />
        {#key info.panel_enabled}
            <Switch
                label={t("telegram-panel")}
                checked={info.panel_enabled}
                on:change={() => change("telegram_set_panel", { enabled: !info?.panel_enabled })}
            />
        {/key}
        <Space h="xs" />
        {#if info.panel_enabled}
            <Text size="sm" color={panel === "online" ? "green" : "gray"}>{t(`telegram-panel-${panel}`)}</Text>
        {/if}
        <Text size="sm" color="gray">{t("telegram-panel-desc")}</Text>
    {/if}
{/if}

<style lang="scss">
.buttons {
    display: flex;
    flex-wrap: wrap;
    gap: 0.5rem;
}

.code {
    margin: 0.25rem 0;
    font-size: 1.8rem;
    font-weight: 600;
    letter-spacing: 0.3rem;
    color: #52fefe;
}
</style>
