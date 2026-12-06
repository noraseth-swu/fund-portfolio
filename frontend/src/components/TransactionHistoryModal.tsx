import React, { useState, useEffect } from 'react';
import { Trash2, Calendar, FileText } from 'lucide-react';
import { getTransactions, deleteTransaction, type Transaction } from '../lib/api';
import { PlatformBadge } from './PlatformBadge';
import { useI18n } from '../lib/i18n';
import { useConfirm } from '../lib/confirm';
import { useToast } from '../lib/toast';
import { Modal } from './ui/Modal';

interface Props {
  isOpen: boolean;
  onClose: () => void;
  onChanged: () => void;
}

export const TransactionHistoryModal: React.FC<Props> = ({ isOpen, onClose, onChanged }) => {
  const { t } = useI18n();
  const confirm = useConfirm();
  const toast = useToast();
  const [transactions, setTransactions] = useState<Transaction[]>([]);
  const [loading, setLoading] = useState(false);
  const [deletingId, setDeletingId] = useState<string | null>(null);

  const loadData = async () => {
    setLoading(true);
    try {
      const data = await getTransactions();
      setTransactions(data);
    } catch (e) {
      console.error(e);
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    if (isOpen) {
      loadData();
    }
  }, [isOpen]);

  const handleDelete = async (id: string) => {
    const ok = await confirm({ message: t('confirmDelete'), variant: 'danger' });
    if (!ok) return;
    setDeletingId(id);
    try {
      await deleteTransaction(id);
      await loadData();
      onChanged();
    } catch (e) {
      console.error(e);
      toast.error(t('deleteFailed'));
    } finally {
      setDeletingId(null);
    }
  };

  return (
    <Modal
      isOpen={isOpen}
      onClose={onClose}
      maxWidthClass="max-w-4xl"
      title={
        <span className="flex items-center gap-2">
          <Calendar className="w-5 h-5 text-indigo-400" />
          <span>{t('historyTitle')}</span>
        </span>
      }
      footer={
        <div className="flex justify-end">
          <button
            type="button"
            onClick={onClose}
            className="btn-header-secondary px-4 py-2 rounded-xl border text-xs font-semibold transition cursor-pointer"
          >
            {t('btnClose')}
          </button>
        </div>
      }
    >
      <div className="overflow-y-auto border border-slate-200 dark:border-slate-800 rounded-xl">
          {loading ? (
            <div className="p-8 text-center text-slate-400 text-sm">{t('loading')}</div>
          ) : transactions.length === 0 ? (
            <div className="p-8 text-center text-slate-500 text-sm flex flex-col items-center gap-2">
              <FileText className="w-8 h-8 text-slate-600" />
              <span>{t('noHistory')}</span>
            </div>
          ) : (
            <table className="w-full text-left text-xs sm:text-sm">
              <thead className="bg-slate-50 dark:bg-slate-950/80 text-slate-500 dark:text-slate-400 sticky top-0 border-b border-slate-200 dark:border-slate-800 uppercase text-xs tracking-wider">
                <tr>
                  <th className="py-3 px-4">{t('transDate')}</th>
                  <th className="py-3 px-4">{t('transType')}</th>
                  <th className="py-3 px-4">{t('fundHeader')}</th>
                  <th className="py-3 px-4">{t('platformHeader')}</th>
                  <th className="py-3 px-4 text-right">{t('unitsHeader')}</th>
                  <th className="py-3 px-4 text-right">{t('navOnEffective')}</th>
                  <th className="py-3 px-4 text-right">{t('totalAmount')}</th>
                  <th className="py-3 px-4 text-center">{t('actionManage')}</th>
                </tr>
              </thead>
              <tbody className="divide-y divide-slate-800/60 text-slate-200">
                {transactions.map((item) => (
                  <tr key={item.id} className="hover:bg-slate-800/30 transition">
                    <td className="py-3 px-4 whitespace-nowrap text-slate-400 font-mono">{item.trans_date}</td>
                    <td className="py-3 px-4 whitespace-nowrap">
                      <span
                        className={`inline-block px-2 py-0.5 rounded-md text-[10px] font-bold ${
                          item.trans_type === 'BUY'
                            ? 'bg-emerald-950 text-emerald-400 border border-emerald-800/60'
                            : item.trans_type === 'SELL'
                            ? 'bg-rose-950 text-rose-400 border border-rose-800/60'
                            : 'bg-amber-950 text-amber-400 border border-amber-800/60'
                        }`}
                      >
                        {item.trans_type}
                      </span>
                    </td>
                    <td className="py-3 px-4 font-semibold text-white whitespace-nowrap">
                      {item.fund_abbr || item.proj_id}
                    </td>
                    <td className="py-3 px-4 whitespace-nowrap">
                      <PlatformBadge platform={item.platform} />
                    </td>
                    <td className="py-3 px-4 text-right font-mono text-slate-300">
                      {parseFloat(item.units).toLocaleString(undefined, { minimumFractionDigits: 4 })}
                    </td>
                    <td className="py-3 px-4 text-right font-mono text-slate-300">
                      {parseFloat(item.unit_price).toFixed(4)}
                    </td>
                    <td className="py-3 px-4 text-right font-mono font-bold text-white">
                      {parseFloat(item.total_amount).toLocaleString(undefined, { minimumFractionDigits: 2 })}
                    </td>
                    <td className="py-3 px-4 text-center">
                      <button
                        onClick={() => handleDelete(item.id)}
                        disabled={deletingId === item.id}
                        className="text-slate-400 hover:text-rose-500 p-2 rounded-lg hover:bg-rose-50 dark:hover:bg-rose-950/30 transition disabled:opacity-50 cursor-pointer min-w-[36px] min-h-[36px] inline-flex items-center justify-center focus-visible:ring-2 focus-visible:ring-rose-500"
                        title={t('deleteTransTooltip')}
                        aria-label={t('deleteTransTooltip')}
                      >
                        <Trash2 className="w-4 h-4" />
                      </button>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          )}
        </div>
    </Modal>
  );
};
