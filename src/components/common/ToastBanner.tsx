import { AnimatePresence, motion } from 'framer-motion';
import { CheckCircle2, Info, XCircle } from 'lucide-react';
import { useUIStore } from '@/store/useUIStore';

export function ToastBanner() {
  const toast = useUIStore((s) => s.toast);

  return (
    <AnimatePresence>
      {toast && (
        <motion.div
          key={toast.id}
          initial={{ opacity: 0, y: -12 }}
          animate={{ opacity: 1, y: 0 }}
          exit={{ opacity: 0, y: -10 }}
          transition={{ duration: 0.16 }}
          className="studio-floating pointer-events-none fixed top-14 left-1/2 z-[60] flex -translate-x-1/2 items-center gap-2 rounded-lg px-3.5 py-2 text-xs font-medium text-[var(--text-primary)]"
        >
          {toast.tone === 'success' ? (
            <CheckCircle2 size={14} className="text-[var(--accent)]" />
          ) : toast.tone === 'error' ? (
            <XCircle size={14} className="text-[var(--danger)]" />
          ) : (
            <Info size={14} className="text-[var(--text-secondary)]" />
          )}
          <span>{toast.message}</span>
        </motion.div>
      )}
    </AnimatePresence>
  );
}
