export type SpineStep = { name: string; state: string; seconds: number | null }

export type SpineView = {
  port: number
  tone: 'success' | 'error' | 'suggestion' | 'inactive'
  title: string
  detail: string
  percent: number | null
  watching: boolean | null
  error: string
  steps: SpineStep[]
  isOpen: boolean
  job: { percent: number; text: string; current: string } | null
  fixes: string[]
  note: string
}

declare module 'claude-code' {
  interface PluginState {
    'spine-indicator': { view: Shaped<SpineView | null> }
  }
}
