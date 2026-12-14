import assert from 'node:assert/strict'
import { once } from 'node:events'
import { createServer, request } from 'node:http'
import type { Server } from 'node:http'
import { connect, createServer as createTcpServer } from 'node:net'
import type { AddressInfo, Server as TcpServer } from 'node:net'
import { after, describe, test } from 'node:test'
import { createApi } from '../src/api.ts'
import { createAuth } from '../src/auth.ts'
import { createBackend } from '../src/backend.ts'
import type { Verdict } from '../src/backend.ts'
import { createProxy, isLocalAddress } from '../src/proxy.ts'

const servers: (Server | TcpServer)[] = []
after(() => {
  for (const server of servers) {
    if ('closeAllConnections' in server) server.closeAllConnections()
    server.close()
  }
})

async function listen(server: Server | TcpServer): Promise<number> {
  servers.push(server)
  server.listen(0, '127.0.0.1')
  await once(server, 'listening')
  return (server.address() as AddressInfo).port
}

const verdict = (allowed: boolean): Verdict => ({
  allowed,
  reason: allowed ? 'default' : 'block_rule',
  category: allowed ? null : '<script>',
})

const check = async (url: string) => verdict(!url.includes('blocked'))

function viaProxy(port: number, target: string): Promise<{ status: number; body: string }> {
  return new Promise((resolve, reject) => {
    const req = request({ host: '127.0.0.1', port, path: target }, (res) => {
      let body = ''
      res.on('data', (chunk) => (body += chunk))
      res.on('end', () => resolve({ status: res.statusCode!, body }))
    })
    req.on('error', reject)
    req.end()
  })
}

function tunnel(port: number, authority: string): Promise<string> {
  return new Promise((resolve, reject) => {
    const socket = connect(port, '127.0.0.1', () => {
      socket.write(`CONNECT ${authority} HTTP/1.1\r\nHost: ${authority}\r\n\r\n`)
    })
    let received = ''
    socket.on('data', (chunk) => {
      received += chunk
      if (received.includes('200 Connection') && !received.includes('ping')) socket.write('ping')
      if (received.includes('ping')) socket.end()
    })
    socket.on('close', () => resolve(received))
    socket.on('error', reject)
  })
}

describe('proxy', async () => {
  const origin = await listen(createServer((req, res) => res.end(`origin ${req.url}`)))
  const echo = await listen(createTcpServer((socket) => socket.pipe(socket)))
  const open = await listen(
    createProxy({ check, connectPorts: new Set([echo]), failOpen: false, isForbiddenAddress: () => false }),
  )

  test('forwards allowed HTTP requests', async () => {
    const result = await viaProxy(open, `http://127.0.0.1:${origin}/page?a=1`)
    assert.deepEqual(result, { status: 200, body: 'origin /page?a=1' })
  })

  test('serves an escaped block page', async () => {
    const result = await viaProxy(open, `http://127.0.0.1:${origin}/blocked`)
    assert.equal(result.status, 403)
    assert.match(result.body, /Доступ заборонено/)
    assert.doesNotMatch(result.body, /<script>/)
  })

  test('tunnels allowed CONNECT and refuses the rest', async () => {
    assert.match(await tunnel(open, `127.0.0.1:${echo}`), /200 Connection Established[\s\S]*ping/)
    assert.match(await tunnel(open, `blocked.test:${echo}`), /403/)
    assert.match(await tunnel(open, '127.0.0.1:22'), /403/)
    assert.match(await tunnel(open, `user@127.0.0.1:${echo}`), /400/)
  })

  test('tries every address of a host name', async () => {
    // `localhost` resolves to ::1 and 127.0.0.1; these servers listen on the latter only.
    assert.equal((await viaProxy(open, `http://localhost:${origin}/a`)).status, 200)
    assert.match(await tunnel(open, `localhost:${echo}`), /200 Connection Established/)
  })

  test('drops the origin connection when the client gives up', async () => {
    let arrived!: () => void
    let closed!: () => void
    const wasRequested = new Promise<void>((resolve) => (arrived = resolve))
    const wasClosed = new Promise<string>((resolve) => (closed = () => resolve('closed')))
    const silent = await listen(
      createServer((req) => {
        req.socket.on('close', closed)
        arrived()
      }),
    )
    const req = request({ host: '127.0.0.1', port: open, path: `http://127.0.0.1:${silent}/` })
    req.on('error', () => {})
    req.end()
    await wasRequested
    req.destroy()
    const timeout = new Promise<string>((resolve) => setTimeout(resolve, 2000, 'still open').unref())
    assert.equal(await Promise.race([wasClosed, timeout]), 'closed')
  })

  test('refuses local targets by default', async () => {
    const strict = await listen(createProxy({ check, connectPorts: new Set([echo]), failOpen: false }))
    assert.equal((await viaProxy(strict, `http://127.0.0.1:${origin}/`)).status, 403)
    assert.equal((await viaProxy(strict, `http://localhost:${origin}/`)).status, 403)
    assert.match(await tunnel(strict, `127.0.0.1:${echo}`), /403/)
    assert.ok(isLocalAddress('::ffff:127.0.0.1', 6))
    assert.ok(!isLocalAddress('93.184.216.34', 4))
  })

  test('fails closed when the check is unavailable', async () => {
    const broken = await listen(
      createProxy({
        check: async () => {
          throw new Error('down')
        },
        connectPorts: new Set([443]),
        failOpen: false,
      }),
    )
    assert.equal((await viaProxy(broken, 'http://example.test/')).status, 403)
  })
})

describe('admin API', async () => {
  const seen: string[] = []
  const backendPort = await listen(
    createServer((req, res) => {
      seen.push(`${req.method} ${req.url} ${req.headers['x-internal-token']}`)
      res.writeHead(200, { 'content-type': 'application/json' }).end('[]')
    }),
  )
  const auth = createAuth('correct-password', 'session-secret-0123')
  const api = await listen(createApi(auth, createBackend(`http://127.0.0.1:${backendPort}`, 'internal')))
  const base = `http://127.0.0.1:${api}`
  const login = (password: string) =>
    fetch(`${base}/api/auth/login`, { method: 'POST', body: JSON.stringify({ password }) })

  test('requires a valid token and forwards only known routes', async () => {
    assert.equal((await fetch(`${base}/api/rules`)).status, 401)

    const { token } = (await (await login('correct-password')).json()) as { token: string }
    const headers = { authorization: `Bearer ${token}` }
    assert.equal((await fetch(`${base}/api/logs?blocked=true`, { headers })).status, 200)
    assert.equal((await fetch(`${base}/api/health`, { headers })).status, 404)
    assert.deepEqual(seen, ['GET /logs?blocked=true internal'])
  })

  test('expires tokens and rejects tampering', () => {
    let time = 0
    const clock = createAuth('correct-password', 'session-secret-0123', () => time)
    const token = clock.login('correct-password')!
    assert.ok(clock.verify(token))
    assert.ok(!clock.verify(`9${token}`))
    time = 9 * 60 * 60 * 1000
    assert.ok(!clock.verify(token))
  })

  test('limits repeated failed logins', async () => {
    for (let i = 0; i < 5; i++) assert.equal((await login('nope')).status, 401)
    assert.equal((await login('correct-password')).status, 429)
  })
})
