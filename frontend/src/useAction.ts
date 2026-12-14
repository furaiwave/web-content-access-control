import { ref } from 'vue'

/** Runs a request and keeps its error message for display. */
export function useAction() {
  const error = ref('')
  async function run(action: () => Promise<void>): Promise<void> {
    error.value = ''
    try {
      await action()
    } catch (e) {
      error.value = e instanceof Error ? e.message : String(e)
    }
  }
  return { error, run }
}
