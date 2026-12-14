import { createHash, createHmac, timingSafeEqual } from 'node:crypto'

const TOKEN_TTL_MS = 8 * 60 * 60 * 1000

function equal(a: string, b: string): boolean {
  const digest = (s: string) => createHash('sha256').update(s).digest()
  return timingSafeEqual(digest(a), digest(b))
}

export function createAuth(password: string, secret: string, now: () => number = Date.now) {
  // The password is part of the key, so changing it revokes issued tokens.
  const key = createHmac('sha256', secret).update(password).digest()
  const sign = (payload: string) => createHmac('sha256', key).update(payload).digest('base64url')

  return {
    login(candidate: string): string | null {
      if (!equal(candidate, password)) return null
      const expires = String(now() + TOKEN_TTL_MS)
      return `${expires}.${sign(expires)}`
    },
    verify(token: string): boolean {
      const [expires, signature, ...rest] = token.split('.')
      if (!expires || !signature || rest.length) return false
      return equal(signature, sign(expires)) && Number(expires) > now()
    },
  }
}

export type Auth = ReturnType<typeof createAuth>

/** Sliding-window limiter for failed logins. */
export function createLimiter(max = 5, windowMs = 60_000, now: () => number = Date.now) {
  const failures = new Map<string, number[]>()
  const recent = (key: string) => (failures.get(key) ?? []).filter((t) => now() - t < windowMs)
  return {
    blocked: (key: string) => recent(key).length >= max,
    fail: (key: string) => void failures.set(key, [...recent(key), now()]),
    reset: (key: string) => void failures.delete(key),
  }
}
