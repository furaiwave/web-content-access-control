import { createServer } from 'node:http'
import type { IncomingMessage, ServerResponse } from 'node:http'
import { createLimiter } from './auth.ts'
import type { Auth } from './auth.ts'
import type { Backend } from './backend.ts'
import { clientIp, readBody, sendJson } from './http.ts'

// Only these backend routes are exposed to the admin panel.
const FORWARDED = /^\/api(\/(check|rules|categories|groups|clients|logs|stats)(\/\d+)?)$/

export function createApi(auth: Auth, backend: Backend) {
  const limiter = createLimiter()

  async function handle(req: IncomingMessage, res: ServerResponse): Promise<void> {
    const url = new URL(req.url ?? '/', 'http://gateway')
    const method = req.method ?? 'GET'

    const body = await readBody(req)
    if (body === null) return sendJson(res, 413, { error: 'request body too large' })

    if (url.pathname === '/api/auth/login' && method === 'POST') {
      const ip = clientIp(req)
      if (limiter.blocked(ip)) return sendJson(res, 429, { error: 'too many attempts' })
      let password: unknown
      try {
        password = JSON.parse(body)?.password
      } catch {
        return sendJson(res, 400, { error: 'invalid JSON' })
      }
      const token = typeof password === 'string' ? auth.login(password) : null
      if (!token) {
        limiter.fail(ip)
        return sendJson(res, 401, { error: 'wrong password' })
      }
      limiter.reset(ip)
      return sendJson(res, 200, { token })
    }

    const token = req.headers.authorization?.replace(/^Bearer /, '') ?? ''
    if (!auth.verify(token)) return sendJson(res, 401, { error: 'unauthorized' })

    const path = FORWARDED.exec(url.pathname)?.[1]
    if (!path) return sendJson(res, 404, { error: 'not found' })

    let upstream: Response
    try {
      upstream = await backend.request(method, path + url.search, body || undefined)
    } catch {
      return sendJson(res, 502, { error: 'backend unavailable' })
    }
    const type = upstream.headers.get('content-type')
    res.writeHead(upstream.status, {
      ...(type && { 'content-type': type }),
      'cache-control': 'no-store',
    })
    res.end(Buffer.from(await upstream.arrayBuffer()))
  }

  return createServer((req, res) => {
    handle(req, res).catch((error: unknown) => {
      console.error('api error:', error)
      if (!res.headersSent) sendJson(res, 500, { error: 'internal error' })
      else res.destroy()
    })
  })
}
