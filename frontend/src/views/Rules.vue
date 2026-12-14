<script setup lang="ts">
import { Trash2, X } from '@lucide/vue'
import { computed, onMounted, reactive, ref, watch } from 'vue'
import ConfirmButton from '@/components/ConfirmButton.vue'
import ErrorAlert from '@/components/ErrorAlert.vue'
import OptionSelect from '@/components/OptionSelect.vue'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card'
import { Input } from '@/components/ui/input'
import { Switch } from '@/components/ui/switch'
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table'
import { api, KINDS } from '../api'
import type { Category, Rule, RuleAction, RuleKind } from '../api'
import { useAction } from '../useAction'

const rules = ref<Rule[]>([])
const categories = ref<Category[]>([])
const search = ref('')
const categoryName = ref('')
const form = reactive({
  kind: 'domain' as RuleKind,
  pattern: '',
  action: 'block' as RuleAction,
  category_id: 0, // 0 stands for "every group"
})
const { error, run } = useAction()

const actionOptions: { value: RuleAction; label: string }[] = [
  { value: 'block', label: 'Блокувати' },
  { value: 'allow', label: 'Дозволити' },
]
const kindOptions = computed(() =>
  (Object.keys(KINDS) as RuleKind[]).map((kind) => ({
    value: kind,
    label: KINDS[kind],
    disabled: kind === 'keyword' && form.action === 'allow',
  })),
)
const categoryOptions = computed(() => [
  { value: 0, label: 'Для всіх груп' },
  ...categories.value.map((c) => ({ value: c.id, label: c.name })),
])

const visible = computed(() => {
  const query = search.value.trim().toLowerCase()
  return rules.value.filter((r) => !query || `${r.pattern} ${r.category ?? ''}`.toLowerCase().includes(query))
})

// Allow rules are global and cannot be keywords.
watch(
  () => form.action,
  (action) => {
    if (action !== 'allow') return
    form.category_id = 0
    if (form.kind === 'keyword') form.kind = 'domain'
  },
)

async function load() {
  ;[rules.value, categories.value] = await Promise.all([
    api<Rule[]>('/rules'),
    api<Category[]>('/categories'),
  ])
  // The selected category may have just been deleted.
  if (!categories.value.some((c) => c.id === form.category_id)) form.category_id = 0
}

const change = (path: string, method: string, body?: unknown) =>
  run(async () => {
    await api(path, method, body)
    await load()
  })

const addRule = () =>
  run(async () => {
    await api('/rules', 'POST', { ...form, category_id: form.category_id || null })
    form.pattern = ''
    await load()
  })

const addCategory = () =>
  run(async () => {
    await api('/categories', 'POST', { name: categoryName.value })
    categoryName.value = ''
    await load()
  })

onMounted(() => run(load))
</script>

<template>
  <h1 class="text-2xl font-semibold">Правила фільтрації</h1>
  <ErrorAlert :message="error" />

  <Card>
    <CardContent>
      <form class="flex flex-wrap gap-2" @submit.prevent="addRule">
        <OptionSelect v-model="form.action" :options="actionOptions" label="Дія" />
        <OptionSelect v-model="form.kind" :options="kindOptions" label="Тип" />
        <Input v-model="form.pattern" class="min-w-56 flex-1" placeholder="example.com" aria-label="Шаблон" required />
        <OptionSelect
          v-model="form.category_id"
          :options="categoryOptions"
          :disabled="form.action === 'allow'"
          label="Категорія"
        />
        <Button type="submit">Додати</Button>
      </form>
    </CardContent>
  </Card>

  <Card>
    <CardContent class="flex flex-col gap-4">
      <Input v-model="search" class="max-w-xs" placeholder="Пошук" aria-label="Пошук" />
      <Table>
        <TableHeader>
          <TableRow>
            <TableHead>Увімк.</TableHead>
            <TableHead>Дія</TableHead>
            <TableHead>Тип</TableHead>
            <TableHead>Шаблон</TableHead>
            <TableHead>Категорія</TableHead>
            <TableHead />
          </TableRow>
        </TableHeader>
        <TableBody>
          <TableRow v-for="rule in visible" :key="rule.id">
            <TableCell>
              <Switch
                :model-value="rule.enabled"
                :aria-label="`Увімкнути ${rule.pattern}`"
                @update:model-value="change(`/rules/${rule.id}`, 'PATCH', { enabled: $event })"
              />
            </TableCell>
            <TableCell>
              <Badge :variant="rule.action === 'block' ? 'destructive' : 'outline'" :class="rule.action === 'allow' && 'text-success border-success'">
                {{ rule.action === 'block' ? 'Блок' : 'Дозвіл' }}
              </Badge>
            </TableCell>
            <TableCell>{{ KINDS[rule.kind] }}</TableCell>
            <TableCell class="min-w-48 font-mono break-all whitespace-normal">{{ rule.pattern }}</TableCell>
            <TableCell>{{ rule.category ?? '—' }}</TableCell>
            <TableCell class="text-right">
              <Button
                variant="ghost"
                size="icon-sm"
                :aria-label="`Видалити ${rule.pattern}`"
                @click="change(`/rules/${rule.id}`, 'DELETE')"
              >
                <Trash2 class="text-destructive" />
              </Button>
            </TableCell>
          </TableRow>
        </TableBody>
      </Table>
    </CardContent>
  </Card>

  <Card>
    <CardHeader><CardTitle>Категорії</CardTitle></CardHeader>
    <CardContent class="flex flex-col gap-4">
      <div class="flex flex-wrap gap-2">
        <Badge v-for="c in categories" :key="c.id" variant="outline" class="py-1 pl-3 text-sm">
          {{ c.name }}
          <ConfirmButton
            :title="`Видалити категорію «${c.name}»?`"
            description="Разом із нею буде видалено всі її правила."
            @confirm="change(`/categories/${c.id}`, 'DELETE')"
          >
            <Button variant="ghost" size="icon-xs" :aria-label="`Видалити ${c.name}`"><X /></Button>
          </ConfirmButton>
        </Badge>
      </div>
      <form class="flex gap-2" @submit.prevent="addCategory">
        <Input v-model="categoryName" class="max-w-xs" placeholder="Нова категорія" aria-label="Нова категорія" required />
        <Button type="submit" variant="secondary">Додати</Button>
      </form>
    </CardContent>
  </Card>
</template>
