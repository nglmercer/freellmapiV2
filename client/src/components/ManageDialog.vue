<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref, useId } from 'vue'

defineProps<{ title: string; busy?: boolean }>()
const emit = defineEmits<{ close: [] }>()
const dialog = ref<HTMLDialogElement>()
const titleId = useId()

onMounted(() => dialog.value?.showModal())
onBeforeUnmount(() => dialog.value?.close())
</script>

<template>
  <dialog data-slot="dialog-popup" ref="dialog" class="panel panel-pad" :aria-labelledby="titleId" @cancel.prevent="!busy && emit('close')">
    <div class="stack">
      <h2 :id="titleId" class="page-title">{{ title }}</h2>
      <slot />
    </div>
  </dialog>
</template>

<style scoped>
dialog { color: var(--fg); width: min(36rem, 94vw); overflow-wrap: anywhere; }
dialog::backdrop { background: rgb(0 0 0 / 40%); }
</style>
