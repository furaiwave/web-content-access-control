<script setup lang="ts">
import { Trash2 } from '@lucide/vue'
import { computed, onMounted, reactive, ref } from 'vue'
import ConfirmButton from '@/components/ConfirmButton.vue'
import ErrorAlert from '@/components/ErrorAlert.vue'
import OptionSelect from '@/components/OptionSelect.vue'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Card, CardContent } from '@/components/ui/card'
import { Checkbox } from '@/components/ui/checkbox'
import { Input } from '@/components/ui/input'
import { Label } from '@/components/ui/label'
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table'
import { api } from '../api'
import type { Category, Client, Group, Mode } from '../api'
import { useAction } from '../useAction'

const groups = ref<Group[]>([])
const categories = ref<Category[]>([])
const clients = ref<Client[]>([])
const groupName = ref('')
const client = reactive({ name: '', ip: '', group_id: 0 }) // 0 stands for the default group
const { error, run } = useAction()

const modeOptions: { value: Mode; label: string }[] = [
  { value: 'blocklist', label: 'Чорний список' },
  { value: 'allowlist', label: 'Лише білий список' },
]
const groupOptions = computed(() => [
  { value: 0, label: 'За замовчуванням' },
  ...groups.value.filter((g) => !g.is_default).map((g) => ({ value: g.id, label: g.name })),
])

let queue = Promise.resolve()
let pending = 0 // changes not yet stored on the server

async function load() {
  const data = await Promise.all([
    api<Group[]>('/groups'),
    api<Category[]>('/categories'),
    api<Client[]>('/clients'),
  ])
  // Something changed while loading: this snapshot would overwrite it.
  if (pending) return
  ;[groups.value, categories.value, clients.value] = data
  // The selected group may have just been deleted.
  if (!groups.value.some((x) => x.id === client.group_id)) client.group_id = 0
}

// Changes are sent one at a time; the last one reloads the page.
function change(path: string, method: string, body?: unknown) {
  pending++
  queue = queue.then(() =>
    run(async () => {
      try {
        await api(path, method, body)
      } finally {
        // Reload even on failure so the form shows what is really stored.
        pending--
        await load()
      }
    }),
  )
}

const save = (g: Group) =>
  change(`/groups/${g.id}`, 'PUT', { name: g.name, mode: g.mode, category_ids: g.category_ids })

function setMode(group: Group, mode: Mode) {
  group.mode = mode
  save(group)
}

function toggleCategory(group: Group, id: number, checked: boolean) {
  group.category_ids = checked ? [...group.category_ids, id] : group.category_ids.filter((c) => c !== id)
  save(group)
}

const addGroup = () =>
  run(async () => {
    await api('/groups', 'POST', { name: groupName.value, mode: 'blocklist', category_ids: [] })
    groupName.value = ''
    await load()
  })

const addClient = () =>
  run(async () => {
    await api('/clients', 'POST', { ...client, group_id: client.group_id || null })
    client.name = client.ip = ''
    await load()
  })

const groupOf = (id: number | null) =>
  groups.value.find((g) => (id === null ? g.is_default : g.id === id))?.name

onMounted(() => run(load))
</script>

<template>
  <h1 class="text-2xl font-semibold">Групи доступу</h1>
  <ErrorAlert :message="error" />

  <Card v-for="group in groups" :key="group.id">
    <CardContent class="flex flex-col gap-4">
      <div class="flex flex-wrap items-center gap-2">
        <Input v-model="group.name" class="max-w-xs" aria-label="Назва групи" @change="save(group)" />
        <OptionSelect
          :model-value="group.mode"
          :options="modeOptions"
          label="Режим"
          @update:model-value="setMode(group, $event)"
        />
        <Badge v-if="group.is_default" variant="secondary">за замовчуванням</Badge>
        <ConfirmButton
          v-else
          :title="`Видалити групу «${group.name}»?`"
          description="Її клієнти перейдуть до групи за замовчуванням."
          @confirm="change(`/groups/${group.id}`, 'DELETE')"
        >
          <Button variant="ghost" size="icon-sm" :aria-label="`Видалити ${group.name}`">
            <Trash2 class="text-destructive" />
          </Button>
        </ConfirmButton>
      </div>
      <div v-if="group.mode === 'blocklist'" class="flex flex-wrap items-center gap-4">
        <span class="text-muted-foreground text-sm">Заблоковані категорії:</span>
        <Label v-for="c in categories" :key="c.id">
          <Checkbox
            :model-value="group.category_ids.includes(c.id)"
            @update:model-value="toggleCategory(group, c.id, $event === true)"
          />
          {{ c.name }}
        </Label>
      </div>
      <p v-else class="text-muted-foreground text-sm">Доступні лише ресурси з дозволяючими правилами.</p>
    </CardContent>
  </Card>

  <form class="flex gap-2" @submit.prevent="addGroup">
    <Input v-model="groupName" class="max-w-xs" placeholder="Нова група" aria-label="Нова група" required />
    <Button type="submit" variant="secondary">Створити групу</Button>
  </form>

  <h1 class="mt-4 text-2xl font-semibold">Клієнти</h1>
  <Card>
    <CardContent>
      <form class="flex flex-wrap gap-2" @submit.prevent="addClient">
        <Input v-model="client.name" class="max-w-56" placeholder="Назва (напр. ПК-1)" aria-label="Назва" required />
        <Input v-model="client.ip" class="max-w-56" placeholder="IP-адреса" aria-label="IP-адреса" required />
        <OptionSelect v-model="client.group_id" :options="groupOptions" label="Група" />
        <Button type="submit">Додати клієнта</Button>
      </form>
    </CardContent>
  </Card>
  <Card>
    <CardContent>
      <p v-if="!clients.length" class="text-muted-foreground text-sm">
        Клієнтів немає — всі запити обробляються за групою за замовчуванням.
      </p>
      <Table v-else>
        <TableHeader>
          <TableRow><TableHead>Назва</TableHead><TableHead>IP</TableHead><TableHead>Група</TableHead><TableHead /></TableRow>
        </TableHeader>
        <TableBody>
          <TableRow v-for="c in clients" :key="c.id">
            <TableCell>{{ c.name }}</TableCell>
            <TableCell class="font-mono">{{ c.ip }}</TableCell>
            <TableCell>{{ groupOf(c.group_id) }}</TableCell>
            <TableCell class="text-right">
              <Button variant="ghost" size="icon-sm" :aria-label="`Видалити ${c.name}`" @click="change(`/clients/${c.id}`, 'DELETE')">
                <Trash2 class="text-destructive" />
              </Button>
            </TableCell>
          </TableRow>
        </TableBody>
      </Table>
    </CardContent>
  </Card>
</template>
