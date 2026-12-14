<script setup lang="ts">
import { LayoutDashboard, LogOut, ScrollText, SearchCheck, ShieldBan, Users } from '@lucide/vue'
import { useRouter } from 'vue-router'
import { Button } from '@/components/ui/button'
import { setToken, token } from './session'

const router = useRouter()

const links = [
  { to: '/', label: 'Огляд', icon: LayoutDashboard },
  { to: '/rules', label: 'Правила', icon: ShieldBan },
  { to: '/groups', label: 'Групи та клієнти', icon: Users },
  { to: '/check', label: 'Перевірка URL', icon: SearchCheck },
  { to: '/logs', label: 'Журнал', icon: ScrollText },
]

function logout() {
  setToken(null)
  router.push('/login')
}
</script>

<template>
  <header v-if="token" class="bg-card flex flex-wrap items-center gap-4 border-b px-6 py-3">
    <strong>Контроль веб-доступу</strong>
    <nav class="order-last flex w-full flex-wrap gap-1 md:order-none md:w-auto md:flex-1">
      <RouterLink
        v-for="link in links"
        :key="link.to"
        :to="link.to"
        class="text-muted-foreground hover:text-foreground flex items-center gap-2 rounded-md px-3 py-2 text-sm font-medium"
        exact-active-class="bg-accent !text-accent-foreground"
      >
        <component :is="link.icon" class="size-4" />
        {{ link.label }}
      </RouterLink>
    </nav>
    <Button variant="outline" size="sm" class="ml-auto" @click="logout"><LogOut />Вийти</Button>
  </header>
  <main class="mx-auto flex max-w-5xl flex-col gap-4 p-6">
    <RouterView />
  </main>
</template>
