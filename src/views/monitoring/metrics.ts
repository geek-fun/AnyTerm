import { computed } from 'vue';
import { useLang } from '@/lang';
import { sshErrorText } from '@/common/ssh';
import type { MonitorStatus } from '@/store/monitoringStore';

export const missing = '—';
export const percent = (value?: number) => (value === undefined ? missing : `${value}%`);

export const statusTone = (status: MonitorStatus) => {
  if (status === 'live') return 'success';
  if (['stale', 'unavailable', 'unsupported', 'authRequired'].includes(status)) return 'warning';
  return undefined;
};

export const useMetricLabels = () => {
  const { locale, t } = useLang();
  const clock = computed(
    () =>
      new Intl.DateTimeFormat(locale.value === 'zhCN' ? 'zh-CN' : 'en', {
        hour: '2-digit',
        minute: '2-digit',
        second: '2-digit',
        hour12: false,
      }),
  );
  const numbers = computed(
    () =>
      new Intl.NumberFormat(locale.value === 'zhCN' ? 'zh-CN' : 'en', {
        maximumFractionDigits: 1,
      }),
  );
  const sampleTime = (at?: number) => (at === undefined ? missing : clock.value.format(at));
  const formatUptime = (seconds?: number) => {
    if (seconds === undefined) return missing;
    const hours = Math.floor(seconds / 3600);
    if (hours >= 24)
      return t('monitoring.daysHours', { days: Math.floor(hours / 24), hours: hours % 24 });
    if (hours)
      return t('monitoring.hoursMinutes', { hours, minutes: Math.floor(seconds / 60) % 60 });
    return t('monitoring.minutes', { minutes: Math.floor(seconds / 60) });
  };
  const formatRate = (bytes?: number | null) => {
    if (bytes == null) return missing;
    const units = ['B/s', 'KiB/s', 'MiB/s', 'GiB/s'];
    const unit = bytes < 1024 ? 0 : Math.min(3, Math.floor(Math.log2(bytes) / 10));
    return `${numbers.value.format(bytes / 1024 ** unit)} ${units[unit]}`;
  };
  const errorLabel = (error: string) => {
    switch (error) {
      case 'MONITOR_UNSUPPORTED':
        return t('monitoring.unsupportedDetail');
      case 'MONITOR_TIMEOUT':
        return t('monitoring.timeout');
      case 'MONITOR_DISCONNECTED':
        return t('monitoring.disconnected');
      default:
        return error.startsWith('MONITOR_') ? t('monitoring.sampleFailed') : sshErrorText(error, t);
    }
  };
  return { sampleTime, formatUptime, formatRate, errorLabel };
};
