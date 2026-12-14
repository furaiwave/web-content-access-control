import type { Verdict } from './backend.ts'

const REASONS: Record<string, string> = {
  block_rule: 'Ресурс заблоковано правилом фільтрації.',
  not_in_allowlist: 'Ресурс не входить до списку дозволених.',
  backend_unavailable: 'Сервіс перевірки тимчасово недоступний.',
}

const escape = (value: string) =>
  value.replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`)

export function blockPage(url: string, verdict: Verdict): string {
  const category = verdict.category ? `<p>Категорія: <b>${escape(verdict.category)}</b></p>` : ''
  return `<!doctype html>
<html lang="uk">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Доступ заборонено</title>
<style>body{font-family:system-ui,sans-serif;max-width:32rem;margin:15vh auto;padding:0 1rem}
h1{color:#b91c1c}code{word-break:break-all}</style>
</head>
<body>
<h1>Доступ заборонено</h1>
<p>${REASONS[verdict.reason] ?? 'Доступ до ресурсу обмежено.'}</p>
${category}
<p><code>${escape(url)}</code></p>
</body>
</html>`
}
