<script setup lang="ts">
import { ref } from 'vue'
import { useRouter } from 'vue-router'
import ErrorAlert from '@/components/ErrorAlert.vue'
import { Button } from '@/components/ui/button'
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card'
import { Input } from '@/components/ui/input'
import { Label } from '@/components/ui/label'
import { api } from '../api'
import { setToken } from '../session'
import { useAction } from '../useAction'

const router = useRouter()
const password = ref('')
const { error, run } = useAction()

const login = () =>
  run(async () => {
    const { token } = await api<{ token: string }>('/auth/login', 'POST', { password: password.value })
    setToken(token)
    await router.push('/')
  })
</script>

<template>
  <Card class="mx-auto mt-[12vh] w-full max-w-sm">
    <CardHeader>
      <CardTitle class="text-xl">Вхід адміністратора</CardTitle>
    </CardHeader>
    <CardContent>
      <form class="flex flex-col gap-4" @submit.prevent="login">
        <div class="flex flex-col gap-2">
          <Label for="password">Пароль</Label>
          <Input id="password" v-model="password" type="password" autocomplete="current-password" required />
        </div>
        <Button type="submit">Увійти</Button>
        <ErrorAlert :message="error" />
      </form>
    </CardContent>
  </Card>
</template>
