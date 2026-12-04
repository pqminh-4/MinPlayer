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
          initial={{ opacity: 0, y: -20, scale: 0.95 }}
          animate={{ opacity: 1, y: 0, scale: 1 }}
          exit={{ opacity: 0, y: -16, scale: 0.95 }}
          className="aurora-floating pointer-events-none fixed top-16 left-1/2 z-[60] flex -translate-x-1/2 items-center gap-2 rounded-2xl px-4 py-2.5 text-xs font-medium text-white"
        >
          {toast.tone === 'success' ? (
            <CheckCircle2 size={15} className="text-emerald-400" />
          ) : toast.tone === 'error' ? (
            <XCircle size={15} className="text-rose-400" />
          ) : (
            <Info size={15} className="text-[rgb(var(--aurora-1))]" />
          )}
          <span>{toast.message}</span>
        </motion.div>
      )}
    </AnimatePresence>
  );
}
