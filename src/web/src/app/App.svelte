<script lang="ts">
  import { setLucideProps } from '@lucide/svelte/context';
  import { NoticeArea } from '$lib/notices';
  import { Router } from '$lib/router';
  import { notFound, routes } from './routes';

  // DESIGN.md section 5: one outline set, 1.75 px stroke.
  setLucideProps({ strokeWidth: 1.75 });
</script>

<NoticeArea />
<Router {routes} {notFound} />
