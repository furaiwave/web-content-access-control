<script setup lang="ts">
import { RefreshCw } from '@lucide/vue'
import { onMounted, ref, watch } from 'vue'
import ErrorAlert from '@/components/ErrorAlert.vue'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Card, CardContent } from '@/components/ui/card'
import { Checkbox } from '@/components/ui/checkbox'
import { Label } from '@/components/ui/label'
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table'
import { api, REASONS } from '../api'
import type { LogEntry } from '../api'
import { useAction } from '../useAction'

const PAGE = 50
const logs = ref<LogEntry[]>([])
const blocked = ref(false)
const page = ref(0)
const { error, run } = useAction()

const load = () =>
  run(async () => {
    logs.value = await api<LogEntry[]>(`/logs?blocked=${blocked.value}&limit=${PAGE}&offset=${page.value * PAGE}`)
  })

watch(blocked, () => {
  if (page.value === 0) load()
  else page.value = 0
})
watch(page, load)
onMounted(load)
</script>

<template>
  <h1 class="text-2xl font-semibold">Журнал запитів</h1>
  <div class="flex items-center justify-between gap-2">
    <Label><Checkbox v-model="blocked" />Лише заблоковані</Label>
    <Button variant="outline" size="sm" @click="load"><RefreshCw />Оновити</Button>
  </div>
  <ErrorAlert :message="error" />
  <Card>
    <CardContent>
      <p v-if="!logs.length" class="text-muted-foreground text-sm">Записів немає.</p>
      <Table v-else>
        <TableHeader>
          <TableRow>
            <TableHead>Час</TableHead>
            <TableHead>Клієнт</TableHead>
            <TableHead>URL</TableHead>
            <TableHead>Результат</TableHead>
            <TableHead>Причина</TableHead>
          </TableRow>
        </TableHeader>
        <TableBody>
          <TableRow v-for="log in logs" :key="log.id">
            <TableCell>{{ new Date(log.ts * 1000).toLocaleString('uk-UA') }}</TableCell>
            <TableCell>
              {{ log.client_name ?? log.client_ip ?? '—' }}
              <div class="text-muted-foreground text-xs">{{ log.group_name }}</div>
            </TableCell>
            <TableCell class="font-mono break-all whitespace-normal">{{ log.url }}</TableCell>
            <TableCell>
              <Badge :variant="log.allowed ? 'outline' : 'destructive'" :class="log.allowed && 'text-success border-success'">
                {{ log.allowed ? 'Дозволено' : 'Заблоковано' }}
              </Badge>
            </TableCell>
            <TableCell class="whitespace-normal">
              {{ REASONS[log.reason] ?? log.reason }}
              <div class="text-muted-foreground text-xs">{{ log.category }}</div>
            </TableCell>
          </TableRow>
        </TableBody>
      </Table>
    </CardContent>
  </Card>
  <div class="flex items-center justify-end gap-3">
    <Button variant="outline" size="sm" :disabled="page === 0" @click="page--">Назад</Button>
    <span class="text-muted-foreground text-sm">Сторінка {{ page + 1 }}</span>
    <Button variant="outline" size="sm" :disabled="logs.length < PAGE" @click="page++">Далі</Button>
  </div>
</template>
