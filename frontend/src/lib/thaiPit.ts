import type {
  PayrollYtdTotals,
  TaxBracketStep,
  TaxCalculationResult,
  TaxProfile,
  TaxYearRules,
} from './api';

const BRACKETS: Array<{ min: number; max: number | null; rate: number }> = [
  { min: 0, max: 150_000, rate: 0 },
  { min: 150_000, max: 300_000, rate: 5 },
  { min: 300_000, max: 500_000, rate: 10 },
  { min: 500_000, max: 750_000, rate: 15 },
  { min: 750_000, max: 1_000_000, rate: 20 },
  { min: 1_000_000, max: 2_000_000, rate: 25 },
  { min: 2_000_000, max: 5_000_000, rate: 30 },
  { min: 5_000_000, max: null, rate: 35 },
];

const round2 = (v: number) => Math.round(v * 100) / 100;

export function computeProgressiveBrackets(netTaxableIncome: number): {
  tax: number;
  marginalRate: number;
  brackets: TaxBracketStep[];
} {
  let totalTax = 0;
  let marginalRate = 0;
  const brackets: TaxBracketStep[] = [];

  for (const b of BRACKETS) {
    const taxable =
      netTaxableIncome <= b.min
        ? 0
        : b.max === null
        ? Math.max(0, netTaxableIncome - b.min)
        : Math.max(0, Math.min(netTaxableIncome, b.max) - b.min);
    const taxInBracket = round2(taxable * (b.rate / 100));
    if (taxable > 0) marginalRate = b.rate;
    totalTax += taxInBracket;
    brackets.push({
      min_income: b.min,
      max_income: b.max,
      rate_percent: b.rate,
      taxable_in_bracket: round2(taxable),
      tax_in_bracket: taxInBracket,
    });
  }

  return { tax: round2(totalTax), marginalRate, brackets };
}

export function computeLiveThaiPit(
  totals: PayrollYtdTotals,
  profile: TaxProfile,
  portfolio: { rmf_amount: number; thai_esg_amount: number; ssf_amount: number },
  rules?: TaxYearRules
): TaxCalculationResult & { rmf_used: number } {
  const effectiveRules: TaxYearRules = rules ?? {
    tax_year: profile.tax_year,
    sso_max: profile.tax_year <= 2025 ? 9_000 : 10_500,
    ssf_enabled: profile.tax_year <= 2024,
    ssf_max: profile.tax_year <= 2024 ? 200_000 : 0,
    thai_esg_max: 300_000,
    thai_esgx_enabled: profile.tax_year === 2025,
    thai_esgx_max: profile.tax_year === 2025 ? 300_000 : 0,
    easy_e_receipt_enabled: profile.tax_year <= 2025,
    easy_e_receipt_max: profile.tax_year <= 2025 ? 50_000 : 0,
    domestic_travel_enabled: profile.tax_year === 2025,
    domestic_travel_max: profile.tax_year === 2025 ? 20_000 : 0,
    home_construction_enabled: profile.tax_year <= 2025,
    home_construction_max: profile.tax_year <= 2025 ? 100_000 : 0,
    art_purchase_enabled: profile.tax_year >= 2025,
    art_purchase_max: profile.tax_year >= 2025 ? 100_000 : 0,
  };

  const income401Gross = round2(totals.total_income_40_1);
  const income402 = Math.max(0, profile.income_40_2);
  const totalAssessableBase = round2(income401Gross + income402);

  const pvd15PctCap = round2(income401Gross * 0.15);
  const pvdTotal = Math.min(Math.max(0, totals.pvd_employee), 500_000, pvd15PctCap);
  const pvdUnder10k = Math.min(pvdTotal, 10_000);
  const pvdOver10k = Math.min(Math.max(0, pvdTotal - 10_000), income401Gross);

  const net401 = Math.max(0, income401Gross - pvdOver10k);
  const assessableAfterPvd = round2(net401 + income402);

  const standardExpense = round2(Math.min(assessableAfterPvd * 0.5, 100_000));
  const incomeAfterExpense = round2(Math.max(0, assessableAfterPvd - standardExpense));

  const personal = Math.min(Math.max(0, profile.personal_allowance), 60_000);
  const spouse = Math.min(Math.max(0, profile.spouse_allowance), 60_000);
  const child = Math.max(0, profile.child_allowance);
  const parent = Math.min(Math.max(0, profile.parent_allowance), 120_000);
  const disabled = Math.max(0, profile.disabled_allowance);
  const parentHealth = Math.min(Math.max(0, profile.parent_health_insurance), 15_000);

  const healthCapped = Math.min(Math.max(0, profile.health_insurance), 25_000);
  const lifePlusHealth = Math.min(Math.max(0, profile.life_insurance) + healthCapped, 100_000);

  const sso = Math.min(Math.max(0, totals.social_security), effectiveRules.sso_max);
  const homeInterest = Math.min(Math.max(0, profile.home_loan_interest), 100_000);
  const politicalParty = Math.min(Math.max(0, profile.political_party_donation), 10_000);
  const easyEReceipt = effectiveRules.easy_e_receipt_enabled
    ? Math.min(Math.max(0, profile.easy_e_receipt), effectiveRules.easy_e_receipt_max)
    : 0;
  const domesticTravel = effectiveRules.domestic_travel_enabled
    ? Math.min(Math.max(0, profile.domestic_travel_allowance), effectiveRules.domestic_travel_max)
    : 0;

  const thirtyPctIncome = round2(totalAssessableBase * 0.3);
  const retirementCap = 500_000;
  const remainingAfterPvd = Math.max(0, retirementCap - pvdTotal);

  const rmfMaxQuota = round2(Math.min(thirtyPctIncome, remainingAfterPvd));
  const rmfUsed = round2(Math.min(Math.max(0, portfolio.rmf_amount), rmfMaxQuota));

  const ssfCap = effectiveRules.ssf_enabled
    ? round2(Math.min(thirtyPctIncome, effectiveRules.ssf_max))
    : 0;
  const ssfUsed = round2(
    Math.min(Math.max(0, portfolio.ssf_amount), ssfCap, Math.max(0, remainingAfterPvd - rmfUsed))
  );

  const pensionMax = round2(
    Math.min(totalAssessableBase * 0.15, 200_000, Math.max(0, remainingAfterPvd - rmfUsed - ssfUsed))
  );
  const pensionUsed = round2(Math.min(Math.max(0, profile.pension_insurance), pensionMax));
  const nsfUsed = round2(
    Math.min(
      Math.max(0, profile.nsf_contribution),
      30_000,
      Math.max(0, remainingAfterPvd - rmfUsed - ssfUsed - pensionUsed)
    )
  );

  const thaiEsgMaxQuota = round2(Math.min(thirtyPctIncome, effectiveRules.thai_esg_max));
  const thaiEsgUsed = round2(Math.min(Math.max(0, portfolio.thai_esg_amount), thaiEsgMaxQuota));

  const thaiEsgxMax = effectiveRules.thai_esgx_max ?? (effectiveRules.thai_esgx_enabled ? 300_000 : 0);
  const thaiEsgxUsed = effectiveRules.thai_esgx_enabled
    ? round2(Math.min(Math.max(0, profile.thai_esgx), Math.min(thirtyPctIncome, thaiEsgxMax)))
    : 0;

  const pregnancy = Math.min(Math.max(0, profile.pregnancy_childbirth), 60_000);
  const socialEnt = Math.min(Math.max(0, profile.social_enterprise), 100_000);
  const homeBuild = effectiveRules.home_construction_enabled
    ? Math.min(Math.max(0, profile.home_construction), effectiveRules.home_construction_max)
    : 0;
  const artBuy = effectiveRules.art_purchase_enabled
    ? Math.min(Math.max(0, profile.art_purchase), effectiveRules.art_purchase_max)
    : 0;

  const personalAndOther = round2(
    personal +
      spouse +
      child +
      parent +
      disabled +
      parentHealth +
      lifePlusHealth +
      sso +
      nsfUsed +
      homeInterest +
      pregnancy +
      politicalParty +
      socialEnt +
      easyEReceipt +
      homeBuild +
      artBuy +
      domesticTravel +
      pensionUsed +
      thaiEsgxUsed +
      Math.max(0, profile.other_deduction)
  );

  const portfolioFundDeduction = round2(rmfUsed + ssfUsed + thaiEsgUsed);
  const totalAllowances = round2(pvdUnder10k + personalAndOther + portfolioFundDeduction);

  const beforeDonation = Math.max(0, incomeAfterExpense - totalAllowances);
  const edu2x = round2(Math.min(Math.max(0, profile.donation_education_2x) * 2, beforeDonation * 0.1));
  const afterEdu = Math.max(0, beforeDonation - edu2x);
  const genDon = round2(Math.min(Math.max(0, profile.donation_general), afterEdu * 0.1));
  const donationDeduction = round2(edu2x + genDon);

  const netTaxableIncome = round2(Math.max(0, afterEdu - genDon));
  const { tax: calculatedTax, marginalRate, brackets } = computeProgressiveBrackets(netTaxableIncome);

  const minTax402 =
    income402 >= 120_000 && round2(income402 * 0.005) > 5_000 ? round2(income402 * 0.005) : 0;

  const taxPayable = round2(Math.max(calculatedTax, minTax402));
  const totalTaxWithheld = round2(
    Math.max(0, totals.tax_withheld) + Math.max(0, profile.tax_withheld_40_2)
  );
  const netTaxDueOrRefund = round2(taxPayable - totalTaxWithheld);

  return {
    income_40_1_gross: income401Gross,
    pvd_exempt_over_10k: round2(pvdOver10k),
    income_40_2: round2(income402),
    assessable_income_after_pvd: assessableAfterPvd,
    standard_expense_deduction: standardExpense,
    income_after_expense: incomeAfterExpense,
    pvd_allowance_up_to_10k: round2(pvdUnder10k),
    sso_used: round2(sso),
    personal_and_other_allowances: personalAndOther,
    portfolio_tax_fund_deduction: portfolioFundDeduction,
    total_allowances: totalAllowances,
    income_before_donation: round2(beforeDonation),
    donation_edu_2x_used: edu2x,
    donation_general_used: genDon,
    donation_deduction: donationDeduction,
    net_taxable_income: netTaxableIncome,
    marginal_rate_percent: marginalRate,
    calculated_tax: calculatedTax,
    min_tax_40_2: minTax402,
    tax_payable: taxPayable,
    total_tax_withheld: totalTaxWithheld,
    net_tax_due_or_refund: netTaxDueOrRefund,
    brackets,
    rmf_used: rmfUsed,
  };
}
