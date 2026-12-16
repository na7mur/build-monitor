// Spine. Copyright (c) 2026 Red CodeK and na7mur. All rights reserved.
// Proprietary: no copying, redistribution, derivative works or AI training without written permission. See LICENSE.
import { atom, read, update } from 'claude-code'
import type { Register } from 'claude-code'

import type { SpineView } from '../types'

const PANE = 'spine'
const view = atom({ plugin: 'spine-indicator', key: 'view' } as const, null, { shape: 'view-2' })
const span = (s: number) => (s < 90 ? `${Math.round(s)}s` : `${Math.floor(s / 60)}m ${String(Math.round(s % 60)).padStart(2, '0')}s`)
const clock = (epoch: number) => {
  const d = new Date(epoch * 1000)
  return `${d.getHours()}:${String(d.getMinutes()).padStart(2, '0')}`
}
const marks: Record<string, string> = { done: '✓', now: '▶', failed: '✗', todo: '○' }
const build = /\b(cargo (build|test|clippy)|(npm|pnpm|yarn) (test|run)|pytest|dotnet (build|test)|go (build|test)|gradle|msbuild|cmake --build|make\b|build\w*\.(ps1|sh|bat|cmd))/i

export const register: Register = on => {
  let port = 0
  // Did Spine see the last build or test this session ran?  null: none yet.
  let isWatched: boolean | null = null
  // Where Spine is installed and keeps its data: two lines written when Claude Code was connected.
  let app = ''
  let data = ''
  let note = ''
  let isOpen = false

  on('tool.call', ($, e, next) => {
    if ((e.tool === 'Bash' || e.tool === 'PowerShell') && build.test(e.command)) isWatched = /check\.py["']?\s+(run|affected)\b/.test(e.command)
    if (String(e.tool).endsWith('__watch_log')) isWatched = true
    return next(e)
  })

  on('session.start', async ($, e, next) => {
    const result = await next(e)
    const paths = await $.fs.read(`${$.plugin.root}/app.txt`).catch(() => '')
    ;[app = '', data = ''] = String(paths).replace(/^﻿/, '').split(/\r?\n/)

    // Only the local monitor is asked, no model. It may be on a later port when 8765 was taken.
    const get = async (at: number, path: string) => {
      try {
        const reply = await $.http.fetch(`http://127.0.0.1:${at}${path}`)
        return reply.ok ? JSON.parse(reply.text) : null
      } catch {
        return null
      }
    }
    const find = async () => {
      for (let at = 8765; at <= 8775; at++) if ((await get(at, '/health'))?.app === 'spine') return at
      return 0
    }
    const refresh = async () => {
      if (!port || (await get(port, '/health'))?.app !== 'spine') port = await find()
      const status = port ? await get(port, '/status') : null
      if (!status) return update($, view, () => null)
      const run = status.run
      const last = status.incidents?.filter((i: { severity: string }) => i.severity === 'error').at(-1)
      const known = data ? await $.fs.read(`${data}/fixes.json`).catch(() => '') : ''
      let fixes: string[] = []
      try {
        fixes = Object.values(JSON.parse(String(known) || '{}') as Record<string, { reason: string; fix?: string }>)
          .filter(f => f.fix)
          .slice(-5)
          .map(f => `${f.reason.slice(0, 60)} → ${f.fix}`)
      } catch {
        fixes = []
      }
      let tone: SpineView['tone'] = 'inactive'
      let title = 'Idle'
      let detail = 'No run yet'
      if (run?.state === 'running') {
        tone = 'suggestion'
        title = 'Building'
        detail = run.no_estimate ? run.step : `${run.step} · ${span(run.left)} left`
      } else if (run) {
        tone = run.state === 'passed' ? 'success' : run.state === 'stopped' ? 'error' : 'inactive'
        title = run.state === 'passed' ? 'Passed' : run.state === 'stopped' ? 'Failed' : 'Ended'
        detail = `${run.state === 'stopped' ? `at ${run.step} · ` : ''}${span(run.elapsed)} · ${clock(run.started)}`
      }
      const fresh: SpineView = {
        port,
        tone,
        title,
        detail,
        percent: run?.state === 'running' && !run.no_estimate ? run.percent : null,
        watching: isWatched,
        error: run?.state === 'passed' ? '' : String(last?.reason ?? '').slice(0, 160),
        steps: (run?.steps ?? []).map((s: { name: string; state: string; seconds: number | null }) => ({ name: s.name, state: s.state, seconds: s.seconds })),
        isOpen,
        fixes,
        note,
      }
      if (JSON.stringify(fresh) !== JSON.stringify(await read($, view))) await update($, view, () => fresh)
    }
    $.clock.every(5000, refresh)
    // Not awaited: looking for the monitor must not hold up the session.
    void refresh()
    // Last, and allowed to fail: a taken name must never cost the status line.
    await $.command.register({ name: 'spine-panel', description: 'Open the Spine panel: build progress and controls' }).catch(() => {})
    return result
  })

  on('command.run', { command: 'spine-panel' }, async $ => {
    await $.ui.open({ id: PANE, title: 'Spine' })
    return { text: 'Spine panel opened.' }
  })

  on('ui.render', { component: 'AbovePrompt' }, async ($, e, next) => {
    const now = await read($, view)
    if (!now || e.props.hasSurvey) return next(e)
    const { Box, Button, Text } = $.ui.resolve(e)
    const label = `Spine · ${now.title}${now.percent === null ? '' : ` ${now.percent}%`} · ${now.detail}`
    return (
      <Box gap={1} alignItems="center">
        <Text color={now.tone}>●</Text>
        <Button key="open" plain label={label} onPress={async () => { await $.ui.open({ id: PANE, title: 'Spine' }) }} />
        {now.watching === false && <Text color="warning">not watching this build</Text>}
        {now.watching === true && <Text dimColor>watching</Text>}
      </Box>
    )
  })

  on('ui.render', { component: 'Pane', requestId: PANE }, async ($, e) => {
    const { Box, Button, Text, Progress, Select } = $.ui.resolve(e)
    const now = await read($, view)

    const say = async (text: string) => {
      note = text.slice(0, 600)
      const current = await read($, view)
      if (current) await update($, view, () => ({ ...current, note }))
    }
    // Spine's own scripts, run directly: no model is involved.
    const run = async (script: string, args: string[]) => {
      if (!app) return say('Reconnect Claude Code from the Spine installer to use this.')
      await say('Working…')
      const done = await $.process.run(['python', `${app}/${script}`, ...args], { timeoutMs: 600000 })
      await say((done.stdout || done.stderr).trim().split('\n').slice(-8).join('\n') || 'Done.')
    }

    if (!now) return <Text dimColor>Spine is not running. Start it from the Start menu.</Text>

    const shown = now.steps.filter(s => s.state !== 'done' || (s.seconds ?? 0) >= 1)
    const passed = now.steps.filter(s => s.state === 'done').length
    const toggle = async () => {
      isOpen = !isOpen
      const current = await read($, view)
      if (current) await update($, view, () => ({ ...current, isOpen }))
    }
    // While it builds, or when it failed, the steps are the point; after a pass they fold away.
    const isListed = now.isOpen || now.tone === 'suggestion' || now.tone === 'error'
    const exportChat = async (what: string) => {
      if (what === 'chat') await run('export_chat.py', ['--session', await $.session.id()])
      if (what === 'files') await run('export_chat.py', ['--session', await $.session.id(), '--files'])
    }
    return (
      <Box flexDirection="column" gap={1} paddingX={1}>
        <Box flexDirection="column" borderStyle="round" borderColor={now.tone} paddingX={2} paddingY={1} gap={1}>
          <Box gap={1} alignItems="center">
            <Text color={now.tone} size="heading">●</Text>
            <Text size="heading" weight="semibold">{now.title}</Text>
          </Box>
          <Text dimColor>{now.detail}</Text>
          {now.percent !== null && <Progress label="" value={now.percent} max={100} valueText={`${now.percent}%`} color={now.tone} />}
          {now.error !== '' && <Text color="error">{now.error}</Text>}
        </Box>

        {now.steps.length > 0 && (
          <Box flexDirection="column">
            <Button key="steps" plain label={`${isListed ? '▾' : '▸'} ${passed} of ${now.steps.length} steps passed`} onPress={toggle} />
            {isListed && shown.map(s => (
              <Box justifyContent="space-between" paddingX={2} width="100%">
                <Box gap={1}>
                  <Text color={s.state === 'done' ? 'success' : s.state === 'failed' ? 'error' : s.state === 'now' ? 'suggestion' : 'inactive'}>{marks[s.state] ?? '·'}</Text>
                  <Text>{s.name}</Text>
                </Box>
                <Text dimColor tabular>{s.seconds === null ? '' : span(s.seconds)}</Text>
              </Box>
            ))}
          </Box>
        )}

        <Box flexDirection="column" gap={1}>
          <Button key="affected" variant="primary" label="Run affected checks" onPress={async () => run('check.py', ['affected', '--in', await $.session.cwd()])} />
          <Box gap={2} flexWrap="wrap" alignItems="center">
            <Button key="monitor" plain label="↗ Full monitor" onPress={async () => { await $.http.fetch(`http://127.0.0.1:${now.port}/open`, { method: 'POST', headers: { 'X-Monitor': '1' } }) }} />
            <Button key="watch" plain label="◉ Watch my builds" onPress={async () => { await $.prompt.fill({ text: 'Run builds and tests through Spine (check.py run) so they are watched.' }) }} />
            <Select key="export" value="none" options={[{ value: 'none', label: 'Export…' }, { value: 'chat', label: 'Chat only' }, { value: 'files', label: 'Chat and files' }]} onSelect={exportChat} />
          </Box>
        </Box>

        {now.note !== '' && <Text dimColor>{now.note}</Text>}
        {now.fixes.length > 0 && (
          <Box flexDirection="column">
            <Text weight="semibold">Known fixes</Text>
            {now.fixes.map(fix => <Text dimColor>{fix}</Text>)}
          </Box>
        )}
      </Box>
    )
  })
}
