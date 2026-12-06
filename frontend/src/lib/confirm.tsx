import React, { createContext, useCallback, useContext, useState } from 'react';
import { AlertTriangle } from 'lucide-react';
import { useI18n } from './i18n';
import { Modal } from '../components/ui/Modal';

export interface ConfirmOptions {
  title?: string;
  message: string;
  confirmText?: string;
  cancelText?: string;
  variant?: 'danger' | 'primary';
}

interface ConfirmContextValue {
  confirm: (options: ConfirmOptions) => Promise<boolean>;
}

const ConfirmContext = createContext<ConfirmContextValue>({
  confirm: async () => false,
});

export const ConfirmProvider: React.FC<{ children: React.ReactNode }> = ({ children }) => {
  const { t } = useI18n();
  const [state, setState] = useState<{
    options: ConfirmOptions;
    resolve: (ok: boolean) => void;
  } | null>(null);

  const confirm = useCallback((options: ConfirmOptions) => {
    return new Promise<boolean>((resolve) => {
      setState({ options, resolve });
    });
  }, []);

  const handleClose = (ok: boolean) => {
    if (!state) return;
    state.resolve(ok);
    setState(null);
  };

  const isDanger = (state?.options.variant ?? 'danger') === 'danger';

  return (
    <ConfirmContext.Provider value={{ confirm }}>
      {children}
      <Modal
        isOpen={Boolean(state)}
        onClose={() => handleClose(false)}
        maxWidthClass="max-w-md"
        title={
          <span className="flex items-center gap-2">
            <AlertTriangle
              className={`w-5 h-5 shrink-0 ${
                isDanger ? 'text-rose-500' : 'text-indigo-500'
              }`}
            />
            <span>{state?.options.title || t('confirmActionTitle')}</span>
          </span>
        }
        footer={
          <div className="flex justify-end gap-2">
            <button
              type="button"
              onClick={() => handleClose(false)}
              className="min-h-[44px] sm:min-h-[36px] px-4 py-2 rounded-xl border border-slate-200 dark:border-slate-700 bg-white dark:bg-slate-900 text-xs font-semibold text-slate-700 dark:text-slate-200 hover:bg-slate-100 dark:hover:bg-slate-800 cursor-pointer"
            >
              {state?.options.cancelText || t('btnCancel')}
            </button>
            <button
              type="button"
              onClick={() => handleClose(true)}
              className={`min-h-[44px] sm:min-h-[36px] px-4 py-2 rounded-xl text-white text-xs font-bold cursor-pointer ${
                isDanger
                  ? 'bg-rose-600 hover:bg-rose-500'
                  : 'bg-indigo-600 hover:bg-indigo-500'
              }`}
            >
              {state?.options.confirmText || t('confirm')}
            </button>
          </div>
        }
      >
        <p className="text-xs sm:text-sm text-slate-600 dark:text-slate-300 leading-relaxed">
          {state?.options.message}
        </p>
      </Modal>
    </ConfirmContext.Provider>
  );
};

export function useConfirm() {
  return useContext(ConfirmContext).confirm;
}
