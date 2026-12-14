export interface Verdict {
  allowed: boolean
  reason: 'allow_rule' | 'block_rule' | 'not_in_allowlist' | 'default' | 'backend_unavailable'
  category: string | null
}

export function createBackend(baseUrl: string, token: string) {
  const request = (method: string, path: string, body?: string) =>
    fetch(new URL(path, baseUrl), {
      method,
      body,
      headers: { 'x-internal-token': token, 'content-type': 'application/json' },
      signal: AbortSignal.timeout(5000),
    })

  return {
    request,
    async check(url: string, clientIp: string): Promise<Verdict> {
      const response = await request('POST', '/check', JSON.stringify({ url, client_ip: clientIp, log: true }))
      if (!response.ok) throw new Error(`backend responded ${response.status}`)
      return (await response.json()) as Verdict
    },
  }
}

export type Backend = ReturnType<typeof createBackend>
