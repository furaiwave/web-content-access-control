import { ref } from 'vue'

const KEY = 'wcac-token'

export const token = ref(sessionStorage.getItem(KEY))

export function setToken(value: string | null): void {
  token.value = value
  if (value) sessionStorage.setItem(KEY, value)
  else sessionStorage.removeItem(KEY)
}
