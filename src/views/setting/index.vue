<template>
  <div class="h-full w-full p-4">
    <Tabs default-value="basic" class="h-full flex gap-8">
      <TabsList
        class="flex flex-col items-stretch h-fit w-40 border-r border-border rounded-none bg-transparent p-0 gap-1 py-4"
      >
        <TabsTrigger
          value="basic"
          class="w-full justify-end data-[state=active]:bg-transparent data-[state=active]:text-primary-text data-[state=active]:font-semibold rounded-r-md px-4"
        >
          {{ $t('setting.basic') }}
        </TabsTrigger>
        <TabsTrigger
          value="about"
          class="w-full justify-end data-[state=active]:bg-transparent data-[state=active]:text-primary-text data-[state=active]:font-semibold rounded-r-md px-4"
        >
          {{ $t('setting.about') }}
        </TabsTrigger>
      </TabsList>
      <TabsContent value="basic" class="mt-0 pt-4">
        <basic-setting />
      </TabsContent>
      <TabsContent value="about" class="mt-0 pt-4">
        <basic-setting />
      </TabsContent>
    </Tabs>
  </div>
</template>

<script setup lang="ts">
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/components/ui/tabs';
import BasicSetting from './components/basic.vue';
</script>
