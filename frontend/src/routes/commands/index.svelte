<script lang="ts">
    import { onDestroy } from "svelte"
    import { invoke } from "@tauri-apps/api/core"

    import HDivider from "@/components/elements/HDivider.svelte"
    import Footer from "@/components/Footer.svelte"
    import {
        currentLanguage,
        disableIpc,
        enableIpc,
        ipcConnected,
        isJarvisRunning,
        sendTextCommand,
        translate,
        translations
    } from "@/stores"

    $: t = (key: string) => translate($translations, key)

    interface CommandItem {
        id: string
        description: string
        phrases: string[]
        can_run: boolean
        dangerous: boolean
    }

    interface CommandGroup {
        title: string
        commands: CommandItem[]
    }

    let groups: CommandGroup[] = []
    let query = ""
    let opened: string | null = null    // command with all its phrases shown
    let confirming: string | null = null
    let started: string | null = null

    async function load(_lang: string) {
        try {
            groups = await invoke<CommandGroup[]>("get_command_groups")
        } catch (err) {
            console.error("Failed to load commands:", err)
        }
    }
    $: load($currentLanguage)

    const simplify = (text: string) => text.toLowerCase().replaceAll("ё", "е").trim()

    // every word of the query must be somewhere in the group title or in the phrases
    function filter(groups: CommandGroup[], query: string): CommandGroup[] {
        const words = simplify(query).split(/\s+/).filter(Boolean)
        if (!words.length) return groups

        return groups
            .map(group => ({
                ...group,
                commands: group.commands.filter(cmd => {
                    const text = simplify([group.title, ...cmd.phrases].join(" "))
                    return words.every(word => text.includes(word))
                })
            }))
            .filter(group => group.commands.length)
    }
    $: shown = filter(groups, query)
    $: total = shown.reduce((sum, group) => sum + group.commands.length, 0)

    // t is passed so that the text follows the language
    const readable = (phrase: string, t: (key: string) => string) => {
        const text = phrase
            .replace("{number}", `[${t("commands-number")}]`)
            .replace("{text}", `[${t("commands-text")}]`)
        return text.charAt(0).toUpperCase() + text.slice(1)
    }

    function run(cmd: CommandItem) {
        if (cmd.dangerous && confirming !== cmd.id) {
            confirming = cmd.id
            return
        }
        confirming = null

        const phrase = cmd.phrases.find(p => !p.includes("{"))
        if (!phrase) return
        sendTextCommand(phrase)
        started = cmd.id
        setTimeout(() => { if (started === cmd.id) started = null }, 1200)
    }

    const unsubscribe = isJarvisRunning.subscribe(running => running ? enableIpc() : disableIpc())
    onDestroy(() => {
        unsubscribe()
        disableIpc()
    })
</script>

<div class="commands">
    <input
        type="search"
        placeholder={t('commands-search')}
        aria-label={t('commands-search')}
        bind:value={query}
    />
    <p class="hint">
        {$ipcConnected ? t('commands-hint') : t('commands-offline')}
        <b>{total}</b>
    </p>

    {#each shown as group (group.title)}
        <h2>{group.title} <span>{group.commands.length}</span></h2>
        <ul>
            {#each group.commands as cmd (cmd.id)}
                <li>
                    <div class="row">
                        <button
                            type="button"
                            class="phrase"
                            aria-expanded={opened === cmd.id}
                            on:click={() => opened = opened === cmd.id ? null : cmd.id}
                        >
                            {readable(cmd.phrases[0] ?? cmd.id, t)}
                            {#if cmd.phrases.length > 1}
                                <small title={t('commands-more')}>+{cmd.phrases.length - 1}</small>
                            {/if}
                        </button>
                        {#if cmd.can_run}
                            <button
                                type="button"
                                class="run"
                                class:danger={confirming === cmd.id}
                                disabled={!$ipcConnected}
                                aria-label={readable(cmd.phrases[0] ?? cmd.id, t)}
                                on:click={() => run(cmd)}
                            >
                                {confirming === cmd.id ? t('commands-confirm') : started === cmd.id ? "✓" : "▶"}
                            </button>
                        {/if}
                    </div>
                    {#if cmd.description}
                        <p class="description">{cmd.description}</p>
                    {/if}
                    {#if opened === cmd.id}
                        <p class="phrases">{cmd.phrases.map(p => readable(p, t)).join(" · ")}</p>
                    {/if}
                </li>
            {/each}
        </ul>
    {:else}
        <p class="hint">{t('commands-empty')}</p>
    {/each}
</div>

<HDivider />
<Footer />

<style lang="scss">
.commands {
    padding: 1rem 0;
}

input {
    width: 100%;
    box-sizing: border-box;
    padding: 0.7rem 0.9rem;
    font: inherit;
    color: #fff;
    background: rgba(255, 255, 255, 0.06);
    border: 1px solid rgba(82, 254, 254, 0.25);
    border-radius: 6px;

    &:focus {
        outline: none;
        border-color: #52fefe;
    }
}

.hint, .description, .phrases {
    margin: 0.5rem 0 0;
    font-size: 0.85rem;
    line-height: 1.5;
    color: rgba(255, 255, 255, 0.6);
}

h2 {
    margin: 1.5rem 0 0.4rem;
    font-size: 1rem;
    font-weight: 600;
    color: #52fefe;

    span {
        font-weight: 400;
        color: rgba(255, 255, 255, 0.4);
    }
}

ul {
    margin: 0;
    padding: 0;
    list-style: none;
}

li {
    padding: 0.35rem 0;
    border-bottom: 1px solid rgba(255, 255, 255, 0.07);
}

.row {
    display: flex;
    align-items: center;
    gap: 0.5rem;
}

button {
    font: inherit;
    color: #fff;
    background: none;
    border: 0;
    cursor: pointer;
}

.phrase {
    flex: 1;
    padding: 0.3rem 0;
    text-align: left;

    small {
        margin-left: 0.4rem;
        color: rgba(255, 255, 255, 0.4);
    }
}

.run {
    min-width: 2.2rem;
    padding: 0.3rem 0.6rem;
    border-radius: 4px;
    color: #52fefe;
    background: rgba(82, 254, 254, 0.1);

    &:hover:not(:disabled) {
        background: rgba(82, 254, 254, 0.25);
    }

    &:disabled {
        opacity: 0.3;
        cursor: default;
    }

    &.danger {
        color: #fff;
        background: #b3362c;
    }
}
</style>
