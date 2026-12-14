<script setup lang="ts" generic="T extends string | number">
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select'

defineProps<{
  options: { value: T; label: string; disabled?: boolean }[]
  label: string
  disabled?: boolean
}>()
const model = defineModel<T>({ required: true })
</script>

<template>
  <Select v-model="model" :disabled="disabled">
    <SelectTrigger :aria-label="label" class="min-w-44">
      <SelectValue />
    </SelectTrigger>
    <SelectContent>
      <SelectItem v-for="o in options" :key="o.value" :value="o.value" :disabled="o.disabled">
        {{ o.label }}
      </SelectItem>
    </SelectContent>
  </Select>
</template>
