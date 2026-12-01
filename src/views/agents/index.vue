<template>
  <section class="agents-page">
    <header class="page-header">
      <h1>{{ $t('navigation.agents') }}</h1>
      <div class="segmented" role="group" :aria-label="$t('agents.views')">
        <button
          v-for="item in views"
          :key="item.id"
          type="button"
          :aria-pressed="view === item.id"
          @click="setView(item.id)"
        >
          {{ $t(item.label) }}
        </button>
      </div>
    </header>
    <div v-if="view === 'activity'" class="agents-columns">
      <section class="agent-pane" aria-labelledby="requests-title">
        <h2 id="requests-title">{{ $t('agents.requests') }}</h2>
        <p class="subtle">{{ $t('agents.emptyRequests') }}</p>
      </section>
      <section class="agent-pane agent-detail" aria-labelledby="review-title">
        <h2 id="review-title">{{ $t('agents.review') }}</h2>
        <p>{{ $t('agents.reviewDescription') }}</p>
        <Button type="button" variant="outline" size="sm" @click="setView('access')">
          {{ $t('agents.access') }}
        </Button>
      </section>
    </div>
    <section v-else class="agent-pane client-access" aria-labelledby="client-title">
      <div class="section-heading">
        <h2 id="client-title">{{ $t('agents.localClients') }}</h2>
        <span class="status">{{ $t('agents.unavailable') }}</span>
      </div>
      <p>{{ $t('agents.accessDescription') }}</p>
      <p class="subtle">{{ $t('agents.accessDependency') }}</p>
    </section>
  </section>
</template>

<script setup lang="ts">
import { Button } from '@/components/ui/button';

const route = useRoute();
const router = useRouter();
const view = computed(() => (route.query.view === 'access' ? 'access' : 'activity'));
const views = [
  { id: 'activity', label: 'agents.activity' },
  { id: 'access', label: 'agents.access' },
] as const;

function setView(view: 'activity' | 'access') {
  return router.replace({ name: 'Agents', query: view === 'access' ? { view } : {} });
}
</script>

<style scoped>
.agents-page {
  display: flex;
  min-height: 100%;
  flex-direction: column;
}

.agents-columns {
  display: grid;
  grid-template-columns: minmax(195px, 0.8fr) minmax(0, 1.45fr);
  flex: 1;
}

.agent-pane {
  min-width: 0;
  padding: 20px var(--page-gutter);
}

.agent-pane p {
  margin-block: 9px 12px;
}

.agent-detail {
  border-inline-start: 1px solid hsl(var(--border));
  background: hsl(var(--surface));
}

.client-access {
  max-width: 580px;
}

@media (max-width: 580px) {
  .agents-columns {
    grid-template-columns: minmax(0, 1fr);
    min-height: 0;
  }

  .agent-detail {
    border-inline-start: 0;
    border-block-start: 1px solid hsl(var(--border));
  }
}
</style>
