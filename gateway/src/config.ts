export interface Config {
  adminPassword: string
  sessionSecret: string
  internalToken: string
  backendUrl: string
  host: string
  apiPort: number
  proxyPort: number
  connectPorts: Set<number>
  failOpen: boolean
}

export function loadConfig(env: NodeJS.ProcessEnv = process.env): Config {
  const secret = (name: string, min: number): string => {
    const value = env[name] ?? ''
    if (value.length < min) {
      throw new Error(`${name} must be set and at least ${min} characters long`)
    }
    return value
  }
  const port = (value: string): number => {
    const n = Number(value)
    if (!Number.isInteger(n) || n < 1 || n > 65535) throw new Error(`invalid port: ${value}`)
    return n
  }
  return {
    adminPassword: secret('ADMIN_PASSWORD', 8),
    sessionSecret: secret('SESSION_SECRET', 16),
    internalToken: secret('INTERNAL_TOKEN', 16),
    backendUrl: env.BACKEND_URL ?? 'http://127.0.0.1:4000',
    host: env.GATEWAY_HOST ?? '127.0.0.1',
    apiPort: port(env.API_PORT ?? '3000'),
    proxyPort: port(env.PROXY_PORT ?? '8080'),
    connectPorts: new Set((env.CONNECT_PORTS ?? '443,8443').split(',').map(port)),
    failOpen: env.FAIL_OPEN === 'true',
  }
}
