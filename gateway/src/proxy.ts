import { lookup } from 'node:dns/promises'
import type { LookupAddress } from 'node:dns'
import { createServer, request as httpRequest } from 'node:http'
import type { IncomingHttpHeaders, IncomingMessage, ServerResponse } from 'node:http'
import { BlockList, connect } from 'node:net'
import type { LookupFunction, Socket } from 'node:net'
import { pipeline } from 'node:stream'
import type { Duplex } from 'node:stream'
import type { Verdict } from './backend.ts'
import { blockPage } from './blockPage.ts'
import { clientIp } from './http.ts'

export interface ProxyOptions {
  check: (url: string, clientIp: string) => Promise<Verdict>
  connectPorts: Set<number>
  failOpen: boolean
  /** Overridable so that tests can use a loopback origin. */
  isForbiddenAddress?: (address: string, family: number) => boolean
}

const TIMEOUT_MS = 30_000

// Clients must not reach services local to the gateway host through the proxy.
const local = new BlockList()
local.addSubnet('0.0.0.0', 8)
local.addSubnet('127.0.0.0', 8)
local.addSubnet('169.254.0.0', 16)
local.addAddress('::', 'ipv6')
local.addAddress('::1', 'ipv6')
local.addSubnet('fe80::', 10, 'ipv6')

export const isLocalAddress = (address: string, family: number): boolean =>
  local.check(address, family === 6 ? 'ipv6' : 'ipv4')

const HOP_BY_HOP = ['connection', 'keep-alive', 'proxy-authenticate', 'proxy-authorization', 'proxy-connection', 'te', 'trailer', 'upgrade']

function forwardHeaders(headers: IncomingHttpHeaders, extra: string[] = []): IncomingHttpHeaders {
  const listed = (headers.connection ?? '').split(',').map((h) => h.trim().toLowerCase())
  const drop = new Set([...HOP_BY_HOP, ...listed, ...extra])
  return Object.fromEntries(Object.entries(headers).filter(([name]) => !drop.has(name)))
}

export function createProxy(options: ProxyOptions) {
  const forbidden = options.isForbiddenAddress ?? isLocalAddress

  async function verdictFor(url: string, ip: string): Promise<Verdict> {
    try {
      return await options.check(url, ip)
    } catch (error) {
      console.error('access check failed:', (error as Error).message)
      return { allowed: options.failOpen, reason: 'backend_unavailable', category: null }
    }
  }

  // Resolve once and connect only to those addresses, so DNS cannot change under us.
  // All of them are kept: the first one is not necessarily reachable.
  async function resolve(hostname: string) {
    const host = hostname.replace(/^\[|\]$/g, '')
    const addresses: LookupAddress[] = await lookup(host, { all: true })
    if (addresses.some(({ address, family }) => forbidden(address, family))) return null
    const pinned: LookupFunction = (_name, lookupOptions, callback) => {
      if (lookupOptions.all) callback(null, addresses)
      else callback(null, addresses[0].address, addresses[0].family)
    }
    return { host, lookup: pinned }
  }

  async function onRequest(req: IncomingMessage, res: ServerResponse): Promise<void> {
    const fail = (status: number, message: string) => {
      res.writeHead(status, { 'content-type': 'text/plain; charset=utf-8' })
      res.end(message)
    }

    const url = URL.parse(req.url ?? '')
    if (url?.protocol !== 'http:') return fail(400, 'This is a proxy: an absolute http:// URL is required')

    const verdict = await verdictFor(url.href, clientIp(req))
    if (!verdict.allowed) {
      res.writeHead(403, { 'content-type': 'text/html; charset=utf-8', 'cache-control': 'no-store' })
      res.end(blockPage(url.href, verdict))
      return
    }

    const target = await resolve(url.hostname)
    if (!target) return fail(403, 'Local addresses are not reachable through the proxy')
    if (req.socket.destroyed) return

    const upstream = httpRequest({
      ...target,
      // No pooling: a reused socket that the origin has just closed fails the request.
      agent: false,
      port: url.port || 80,
      method: req.method,
      path: url.pathname + url.search,
      headers: { ...forwardHeaders(req.headers), host: url.host },
      timeout: TIMEOUT_MS,
    })
    upstream.on('timeout', () => upstream.destroy(new Error('upstream timeout')))
    upstream.on('response', (response) => {
      res.writeHead(response.statusCode ?? 502, forwardHeaders(response.headers, ['transfer-encoding']))
      pipeline(response, res, () => {})
    })
    upstream.on('error', () => {
      if (!res.headersSent) fail(502, 'Upstream request failed')
      else res.destroy()
    })
    res.on('close', () => {
      if (!res.writableFinished) upstream.destroy()
    })
    pipeline(req, upstream, () => {})
  }

  async function onConnect(req: IncomingMessage, client: Duplex, head: Buffer): Promise<void> {
    const reply = (status: string) => client.end(`HTTP/1.1 ${status}\r\nConnection: close\r\nContent-Length: 0\r\n\r\n`)

    const authority = /^(\[[\da-fA-F:.]+\]|[^\s/?#@:[\]]+):(\d{1,5})$/.exec(req.url ?? '')
    const url = authority && URL.parse(`https://${req.url}/`)
    if (!authority || !url) return void reply('400 Bad Request')
    const port = Number(authority[2])
    if (!options.connectPorts.has(port)) return void reply('403 Forbidden')

    // TLS is not intercepted, so only the host name can be checked here.
    const verdict = await verdictFor(url.href, clientIp(req))
    if (!verdict.allowed) return void reply('403 Forbidden')

    const target = await resolve(url.hostname).catch(() => undefined)
    if (target === undefined) return void reply('502 Bad Gateway')
    if (!target) return void reply('403 Forbidden')
    if (client.destroyed) return

    const upstream: Socket = connect({ ...target, port })
    let established = false
    upstream.setTimeout(TIMEOUT_MS, () => upstream.destroy())
    upstream.once('connect', () => {
      established = true
      upstream.setTimeout(0)
      client.write('HTTP/1.1 200 Connection Established\r\n\r\n')
      upstream.write(head)
      pipeline(upstream, client, () => {})
      pipeline(client, upstream, () => {})
    })
    upstream.once('error', () => {
      if (!established) reply('502 Bad Gateway')
    })
    client.once('close', () => upstream.destroy())
  }

  const server = createServer((req, res) => {
    onRequest(req, res).catch(() => {
      if (!res.headersSent) {
        res.writeHead(502)
        res.end('Proxy error')
      } else res.destroy()
    })
  })

  server.on('connect', (req: IncomingMessage, client: Duplex, head: Buffer) => {
    // Attach before any await: an unhandled socket error would kill the process.
    client.on('error', () => client.destroy())
    onConnect(req, client, head).catch(() => client.destroy())
  })

  return server
}
