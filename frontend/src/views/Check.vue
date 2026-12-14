<script setup lang="ts">
import { ref } from 'vue'
import ErrorAlert from '@/components/ErrorAlert.vue'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Card, CardContent } from '@/components/ui/card'
import { Input } from '@/components/ui/input'
import { api, REASONS } from '../api'
import type { CheckResult } from '../api'
import { useAction } from '../useAction'

const url = ref('')
const ip = ref('')
const result = ref<CheckResult>()
const { error, run } = useAction()

const check = () =>
  run(async () => {
    result.value = undefined
    result.value = await api<CheckResult>('/check', 'POST', { url: url.value, client_ip: ip.value.trim() || null })
  })
</script>

<template>
  <h1 class="text-2xl font-semibold">Перевірка URL</h1>
  <Card>
    <CardContent>
      <form class="flex flex-wrap gap-2" @submit.prevent="check">
        <Input v-model="url" class="min-w-64 flex-1" placeholder="https://example.com/page" aria-label="URL" required />
        <Input v-model="ip" class="max-w-64" placeholder="IP клієнта (необов’язково)" aria-label="IP клієнта" />
        <Button type="submit">Перевірити</Button>
      </form>
    </CardContent>
  </Card>
  <ErrorAlert :message="error" />
  <Card v-if="result">
    <CardContent class="flex flex-col items-start gap-2 text-sm">
      <Badge class="text-sm" :variant="result.allowed ? 'outline' : 'destructive'" :class="result.allowed && 'text-success border-success'">
        {{ result.allowed ? 'Дозволено' : 'Заблоковано' }}
      </Badge>
      <p class="font-mono break-all">{{ result.url }}</p>
      <p>Причина: {{ REASONS[result.reason] ?? result.reason }}</p>
      <p v-if="result.rule_pattern">Правило: <code>{{ result.rule_pattern }}</code></p>
      <p v-if="result.category">Категорія: {{ result.category }}</p>
      <p>Група: {{ result.group }}<span v-if="result.client"> (клієнт {{ result.client }})</span></p>
    </CardContent>
  </Card>
</template>
