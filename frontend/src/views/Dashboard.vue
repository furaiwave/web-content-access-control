<script setup lang="ts">
import { onMounted, onUnmounted, ref } from 'vue'
import ErrorAlert from '@/components/ErrorAlert.vue'
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card'
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table'
import { api } from '../api'
import type { Stats } from '../api'
import { useAction } from '../useAction'

const stats = ref<Stats>()
const { error, run } = useAction()
const load = () => run(async () => void (stats.value = await api<Stats>('/stats')))

let timer: number
onMounted(() => {
  load()
  timer = window.setInterval(load, 10_000)
})
onUnmounted(() => window.clearInterval(timer))
</script>

<template>
  <h1 class="text-2xl font-semibold">Огляд</h1>
  <ErrorAlert :message="error" />
  <template v-if="stats">
    <div class="grid grid-cols-[repeat(auto-fit,minmax(12rem,1fr))] gap-4">
      <Card
        v-for="metric in [
          { label: 'Запитів за 24 год', value: stats.total, danger: false },
          { label: 'Заблоковано за 24 год', value: stats.blocked, danger: true },
          { label: 'Активних правил', value: stats.rules, danger: false },
          { label: 'Клієнтів', value: stats.clients, danger: false },
        ]"
        :key="metric.label"
      >
        <CardHeader>
          <CardDescription>{{ metric.label }}</CardDescription>
          <CardTitle class="text-3xl" :class="metric.danger && 'text-destructive'">{{ metric.value }}</CardTitle>
        </CardHeader>
      </Card>
    </div>
    <Card>
      <CardHeader><CardTitle>Найчастіше блокуються</CardTitle></CardHeader>
      <CardContent>
        <p v-if="!stats.top_blocked.length" class="text-muted-foreground text-sm">Поки що нічого не заблоковано.</p>
        <Table v-else>
          <TableHeader>
            <TableRow><TableHead>Хост</TableHead><TableHead class="text-right">Спроб</TableHead></TableRow>
          </TableHeader>
          <TableBody>
            <TableRow v-for="item in stats.top_blocked" :key="item.host">
              <TableCell class="break-all whitespace-normal">{{ item.host }}</TableCell>
              <TableCell class="text-right">{{ item.count }}</TableCell>
            </TableRow>
          </TableBody>
        </Table>
      </CardContent>
    </Card>
  </template>
</template>
