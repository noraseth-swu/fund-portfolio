use crate::api::AppState;
use crate::api::auth::AuthUser;
use crate::db::DbPool;
use axum::{
    Json,
    extract::{Path, Query, State},
    http::StatusCode,
    response::IntoResponse,
};
use rust_decimal::Decimal;
use rust_decimal::prelude::ToPrimitive;
use serde::{Deserialize, Serialize};
use sqlx::Row;
use std::sync::Arc;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PayrollLineItem {
    pub label: String,
    /// "INCOME" | "TAX" | "PVD" | "SSO" | "DEDUCTION"
    pub category: String,
    pub amount: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PayrollRecord {
    pub id: String,
    pub user_id: String,
    pub tax_year: i32,
    pub pay_month: String,
    pub employer_name: Option<String>,
    pub gross_salary: f64,
    pub bonus: f64,
    pub other_income: f64,
    pub tax_withheld: f64,
    pub social_security: f64,
    pub pvd_employee: f64,
    pub pvd_employer: f64,
    pub other_deductions: f64,
    pub net_pay: f64,
    pub line_items_json: Option<String>,
    pub source_type: String,
    pub note: Option<String>,
    pub updated_at: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct YearQuery {
    pub year: Option<i32>,
    pub project: Option<bool>,
    pub expected_bonus: Option<f64>,
}

#[derive(Debug, Deserialize)]
pub struct ParsePayrollRequest {
    pub text: Option<String>,
    pub pdf_base64: Option<String>,
    pub image_base64: Option<String>,
    pub mime_type: Option<String>,
}

fn de_null_f64<'de, D>(deserializer: D) -> Result<f64, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let opt = Option::<f64>::deserialize(deserializer)?;
    Ok(opt.unwrap_or(0.0))
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ParsedPayrollDraft {
    pub pay_month: String,
    pub employer_name: Option<String>,
    #[serde(default, deserialize_with = "de_null_f64")]
    pub gross_salary: f64,
    #[serde(default, deserialize_with = "de_null_f64")]
    pub bonus: f64,
    #[serde(default, deserialize_with = "de_null_f64")]
    pub other_income: f64,
    #[serde(default, deserialize_with = "de_null_f64")]
    pub tax_withheld: f64,
    #[serde(default, deserialize_with = "de_null_f64")]
    pub social_security: f64,
    #[serde(default, deserialize_with = "de_null_f64")]
    pub pvd_employee: f64,
    #[serde(default, deserialize_with = "de_null_f64")]
    pub pvd_employer: f64,
    #[serde(default, deserialize_with = "de_null_f64")]
    pub other_deductions: f64,
    #[serde(default, deserialize_with = "de_null_f64")]
    pub net_pay: f64,
    #[serde(default)]
    pub line_items: Vec<PayrollLineItem>,
}

#[derive(Debug, Deserialize)]
pub struct UpsertPayrollRecordRequest {
    pub pay_month: String,
    pub employer_name: Option<String>,
    pub gross_salary: f64,
    pub bonus: f64,
    pub other_income: f64,
    pub tax_withheld: f64,
    pub social_security: f64,
    pub pvd_employee: f64,
    pub pvd_employer: f64,
    pub other_deductions: f64,
    pub net_pay: f64,
    pub line_items: Option<Vec<PayrollLineItem>>,
    pub source_type: Option<String>,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaxProfile {
    pub user_id: String,
    pub tax_year: i32,
    pub income_40_2: f64,
    pub tax_withheld_40_2: f64,
    pub personal_allowance: f64,
    pub spouse_allowance: f64,
    pub child_allowance: f64,
    pub parent_allowance: f64,
    pub disabled_allowance: f64,
    pub parent_health_insurance: f64,
    pub life_insurance: f64,
    pub health_insurance: f64,
    pub pension_insurance: f64,
    pub home_loan_interest: f64,
    pub political_party_donation: f64,
    pub easy_e_receipt: f64,
    pub domestic_travel_allowance: f64,
    pub donation_general: f64,
    pub donation_education_2x: f64,
    pub other_deduction: f64,
    pub nsf_contribution: f64,
    pub pregnancy_childbirth: f64,
    pub social_enterprise: f64,
    pub thai_esgx: f64,
    pub home_construction: f64,
    pub art_purchase: f64,
    pub annualize_projection: bool,
}

impl TaxProfile {
    pub fn default_for(user_id: &str, tax_year: i32) -> Self {
        Self {
            user_id: user_id.to_string(),
            tax_year,
            income_40_2: 0.0,
            tax_withheld_40_2: 0.0,
            personal_allowance: 60_000.0,
            spouse_allowance: 0.0,
            child_allowance: 0.0,
            parent_allowance: 0.0,
            disabled_allowance: 0.0,
            parent_health_insurance: 0.0,
            life_insurance: 0.0,
            health_insurance: 0.0,
            pension_insurance: 0.0,
            home_loan_interest: 0.0,
            political_party_donation: 0.0,
            easy_e_receipt: 0.0,
            domestic_travel_allowance: 0.0,
            donation_general: 0.0,
            donation_education_2x: 0.0,
            other_deduction: 0.0,
            nsf_contribution: 0.0,
            pregnancy_childbirth: 0.0,
            social_enterprise: 0.0,
            thai_esgx: 0.0,
            home_construction: 0.0,
            art_purchase: 0.0,
            annualize_projection: false,
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct UpdateTaxProfileRequest {
    pub income_40_2: f64,
    pub tax_withheld_40_2: f64,
    pub personal_allowance: f64,
    pub spouse_allowance: f64,
    pub child_allowance: f64,
    pub parent_allowance: f64,
    pub disabled_allowance: f64,
    pub parent_health_insurance: f64,
    pub life_insurance: f64,
    pub health_insurance: f64,
    pub pension_insurance: f64,
    pub home_loan_interest: f64,
    pub political_party_donation: f64,
    pub easy_e_receipt: f64,
    pub domestic_travel_allowance: f64,
    pub donation_general: f64,
    pub donation_education_2x: f64,
    pub other_deduction: f64,
    #[serde(default)]
    pub nsf_contribution: f64,
    #[serde(default)]
    pub pregnancy_childbirth: f64,
    #[serde(default)]
    pub social_enterprise: f64,
    #[serde(default)]
    pub thai_esgx: f64,
    #[serde(default)]
    pub home_construction: f64,
    #[serde(default)]
    pub art_purchase: f64,
    pub annualize_projection: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PortfolioTaxPurchases {
    pub rmf_amount: f64,
    pub thai_esg_amount: f64,
    pub ssf_amount: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct TaxBracketStep {
    pub min_income: f64,
    pub max_income: Option<f64>,
    pub rate_percent: f64,
    pub taxable_in_bracket: f64,
    pub tax_in_bracket: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct TaxCalculationResult {
    pub income_40_1_gross: f64,
    pub pvd_exempt_over_10k: f64,
    pub income_40_2: f64,
    pub assessable_income_after_pvd: f64,
    pub standard_expense_deduction: f64,
    pub income_after_expense: f64,
    pub pvd_allowance_up_to_10k: f64,
    pub sso_used: f64,
    pub personal_and_other_allowances: f64,
    pub portfolio_tax_fund_deduction: f64,
    pub total_allowances: f64,
    pub income_before_donation: f64,
    pub donation_edu_2x_used: f64,
    pub donation_general_used: f64,
    pub donation_deduction: f64,
    pub net_taxable_income: f64,
    pub marginal_rate_percent: f64,
    pub calculated_tax: f64,
    pub min_tax_40_2: f64,
    pub tax_payable: f64,
    pub total_tax_withheld: f64,
    /// บวก = จ่ายเพิ่ม, ลบ = ชำระไว้เกิน / ขอคืนภาษี
    pub net_tax_due_or_refund: f64,
    pub brackets: Vec<TaxBracketStep>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TaxQuotaSummary {
    pub rmf_max_quota: f64,
    pub rmf_used: f64,
    pub rmf_remaining: f64,
    pub thai_esg_max_quota: f64,
    pub thai_esg_used: f64,
    pub thai_esg_remaining: f64,
    pub retirement_bucket_cap: f64,
    pub retirement_bucket_used: f64,
    pub retirement_bucket_remaining: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct TaxYearRules {
    pub tax_year: i32,
    pub sso_max: f64,
    pub ssf_enabled: bool,
    pub ssf_max: f64,
    pub thai_esg_max: f64,
    pub thai_esgx_enabled: bool,
    pub thai_esgx_max: f64,
    pub easy_e_receipt_enabled: bool,
    pub easy_e_receipt_max: f64,
    pub domestic_travel_enabled: bool,
    pub domestic_travel_max: f64,
    pub home_construction_enabled: bool,
    pub home_construction_max: f64,
    pub art_purchase_enabled: bool,
    pub art_purchase_max: f64,
}

impl TaxYearRules {
    /// กฎและเพดานลดหย่อนภาษีแยกตามปีภาษี (Immutable สำหรับปีที่ผ่านมาแล้ว)
    pub fn for_year(tax_year: i32) -> Self {
        match tax_year {
            ..=2024 => Self {
                tax_year,
                sso_max: 9_000.0,
                ssf_enabled: true,
                ssf_max: 200_000.0,
                thai_esg_max: 300_000.0,
                thai_esgx_enabled: false,
                thai_esgx_max: 0.0,
                easy_e_receipt_enabled: true,
                easy_e_receipt_max: 50_000.0,
                domestic_travel_enabled: false,
                domestic_travel_max: 0.0,
                home_construction_enabled: true,
                home_construction_max: 100_000.0,
                art_purchase_enabled: false,
                art_purchase_max: 0.0,
            },
            2025 => Self {
                tax_year,
                sso_max: 9_000.0,
                ssf_enabled: false,
                ssf_max: 0.0,
                thai_esg_max: 300_000.0,
                thai_esgx_enabled: true,
                thai_esgx_max: 300_000.0,
                easy_e_receipt_enabled: true,
                easy_e_receipt_max: 50_000.0,
                domestic_travel_enabled: true,
                domestic_travel_max: 20_000.0,
                home_construction_enabled: true,
                home_construction_max: 100_000.0,
                art_purchase_enabled: true,
                art_purchase_max: 100_000.0,
            },
            _ => Self {
                tax_year,
                sso_max: 10_500.0,
                ssf_enabled: false,
                ssf_max: 0.0,
                thai_esg_max: 300_000.0,
                thai_esgx_enabled: false,
                thai_esgx_max: 0.0,
                easy_e_receipt_enabled: false,
                easy_e_receipt_max: 0.0,
                domestic_travel_enabled: false,
                domestic_travel_max: 0.0,
                home_construction_enabled: false,
                home_construction_max: 0.0,
                art_purchase_enabled: true,
                art_purchase_max: 100_000.0,
            },
        }
    }
}

#[derive(Debug, Serialize)]
pub struct TaxSummaryResponse {
    pub tax_year: i32,
    pub months_recorded: usize,
    pub is_projected: bool,
    pub projected_months_added: usize,
    pub expected_bonus: f64,
    pub rules: TaxYearRules,
    pub payroll_totals: PayrollYtdTotals,
    pub profile: TaxProfile,
    pub portfolio_purchases: PortfolioTaxPurchases,
    pub income_tax_baseline: TaxCalculationResult,
    pub with_portfolio: TaxCalculationResult,
    pub quotas: TaxQuotaSummary,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct PayrollYtdTotals {
    pub gross_salary: f64,
    pub bonus: f64,
    pub other_income: f64,
    pub total_income_40_1: f64,
    pub tax_withheld: f64,
    pub social_security: f64,
    pub pvd_employee: f64,
    pub pvd_employer: f64,
    pub other_deductions: f64,
    pub net_pay: f64,
}

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

fn parse_tax_year_from_pay_month(pay_month: &str) -> Option<i32> {
    let parts: Vec<&str> = pay_month.trim().split('-').collect();
    if parts.len() != 2 || parts[0].len() != 4 || parts[1].len() != 2 {
        return None;
    }
    let year: i32 = parts[0].parse().ok()?;
    let month: u32 = parts[1].parse().ok()?;
    if !(1..=12).contains(&month) || !(2000..=2100).contains(&year) {
        return None;
    }
    Some(year)
}

fn dec(v: f64) -> Decimal {
    if !v.is_finite() {
        return Decimal::ZERO;
    }
    Decimal::from_f64_retain(v).unwrap_or(Decimal::ZERO)
}

fn dec_non_neg(v: f64) -> Decimal {
    dec(v).max(Decimal::ZERO)
}

fn dec_to_f64(d: Decimal) -> f64 {
    d.round_dp(2).to_f64().unwrap_or(0.0)
}

fn compute_progressive_brackets_dec(net_income: Decimal) -> (Decimal, Decimal, Vec<TaxBracketStep>) {
    let brackets_def: [(i64, Option<i64>, i64); 8] = [
        (0, Some(150_000), 0),
        (150_000, Some(300_000), 5),
        (300_000, Some(500_000), 10),
        (500_000, Some(750_000), 15),
        (750_000, Some(1_000_000), 20),
        (1_000_000, Some(2_000_000), 25),
        (2_000_000, Some(5_000_000), 30),
        (5_000_000, None, 35),
    ];

    let hundred = Decimal::from(100);
    let mut total_tax = Decimal::ZERO;
    let mut marginal_rate = Decimal::ZERO;
    let mut steps = Vec::with_capacity(8);

    for (min_i, max_opt, rate_i) in brackets_def {
        let min_inc = Decimal::from(min_i);
        let rate = Decimal::from(rate_i);
        let taxable_in_bracket = if net_income <= min_inc {
            Decimal::ZERO
        } else if let Some(max_v) = max_opt {
            (net_income.min(Decimal::from(max_v)) - min_inc).max(Decimal::ZERO)
        } else {
            (net_income - min_inc).max(Decimal::ZERO)
        };
        let tax_in_bracket = (taxable_in_bracket * rate / hundred).round_dp(2);
        if taxable_in_bracket > Decimal::ZERO {
            marginal_rate = rate;
        }
        total_tax += tax_in_bracket;
        steps.push(TaxBracketStep {
            min_income: min_i as f64,
            max_income: max_opt.map(|m| m as f64),
            rate_percent: rate_i as f64,
            taxable_in_bracket: dec_to_f64(taxable_in_bracket),
            tax_in_bracket: dec_to_f64(tax_in_bracket),
        });
    }

    (total_tax.round_dp(2), marginal_rate, steps)
}

pub fn compute_progressive_brackets(net_income: f64) -> (f64, f64, Vec<TaxBracketStep>) {
    let (tax, rate, steps) = compute_progressive_brackets_dec(dec_non_neg(net_income));
    (dec_to_f64(tax), dec_to_f64(rate), steps)
}

/// คำนวณภาษีเงินได้บุคคลธรรมดาตามโครงสร้าง ภ.ง.ด.90/91 ของกรมสรรพากร (ใช้ Decimal เพื่อความแม่นยำทางการเงิน)
pub fn calculate_thai_pit(
    totals: &PayrollYtdTotals,
    profile: &TaxProfile,
    portfolio: &PortfolioTaxPurchases,
) -> (TaxCalculationResult, TaxQuotaSummary) {
    let income_40_1_gross = dec_non_neg(totals.total_income_40_1).round_dp(2);
    let income_40_2 = dec_non_neg(profile.income_40_2).round_dp(2);
    let total_assessable_base = (income_40_1_gross + income_40_2).round_dp(2);

    // กฎ ภ.ง.ด.90: PVD ได้รับยกเว้น/ลดหย่อนรวมกันไม่เกิน 15% ของค่าจ้าง 40(1) และไม่เกิน 500,000 บาท
    // ส่วนไม่เกิน 10,000 บาท ใส่ในใบแนบข้อ 8, ส่วนที่เกิน 10,000 บาท ยกเว้นจากเงินได้ 40(1)
    let d10k = Decimal::from(10_000);
    let d500k = Decimal::from(500_000);
    let pvd_15pct_cap = (income_40_1_gross * dec(0.15)).round_dp(2);
    let pvd_total = dec_non_neg(totals.pvd_employee)
        .min(d500k)
        .min(pvd_15pct_cap);
    let pvd_under_10k = pvd_total.min(d10k);
    let pvd_over_10k = (pvd_total - d10k).max(Decimal::ZERO).min(income_40_1_gross);

    let net_40_1 = (income_40_1_gross - pvd_over_10k).max(Decimal::ZERO);
    let assessable_after_pvd = (net_40_1 + income_40_2).round_dp(2);

    // หักค่าใช้จ่ายเหมา 50% แต่ไม่เกิน 100,000 บาท
    let d100k = Decimal::from(100_000);
    let standard_expense = (assessable_after_pvd * dec(0.5)).min(d100k).round_dp(2);
    let income_after_expense = (assessable_after_pvd - standard_expense)
        .max(Decimal::ZERO)
        .round_dp(2);

    // ค่าลดหย่อนส่วนตัวและครอบครัว
    let personal = dec_non_neg(profile.personal_allowance).min(Decimal::from(60_000));
    let spouse = dec_non_neg(profile.spouse_allowance).min(Decimal::from(60_000));
    let child = dec_non_neg(profile.child_allowance);
    let parent = dec_non_neg(profile.parent_allowance).min(Decimal::from(120_000));
    let disabled = dec_non_neg(profile.disabled_allowance);
    let parent_health = dec_non_neg(profile.parent_health_insurance).min(Decimal::from(15_000));

    // เบี้ยประกันชีวิต + ประกันสุขภาพตนเอง รวมกันไม่เกิน 100,000 บาท (สุขภาพสูงสุด 25,000 บาท)
    let health_capped = dec_non_neg(profile.health_insurance).min(Decimal::from(25_000));
    let life_plus_health = (dec_non_neg(profile.life_insurance) + health_capped).min(d100k);

    let rules = TaxYearRules::for_year(profile.tax_year);
    let sso = dec_non_neg(totals.social_security).min(dec_non_neg(rules.sso_max));

    let home_interest = dec_non_neg(profile.home_loan_interest).min(d100k);
    let political_party = dec_non_neg(profile.political_party_donation).min(d10k);
    let easy_e_receipt = if rules.easy_e_receipt_enabled {
        dec_non_neg(profile.easy_e_receipt).min(dec_non_neg(rules.easy_e_receipt_max))
    } else {
        Decimal::ZERO
    };
    let domestic_travel = if rules.domestic_travel_enabled {
        dec_non_neg(profile.domestic_travel_allowance).min(dec_non_neg(rules.domestic_travel_max))
    } else {
        Decimal::ZERO
    };

    // กองทุนรวมเพื่อการเลี้ยงชีพ (RMF) + SSF + บำนาญ + กอช. + PVD <= 500,000 บาท
    let thirty_pct_income = (total_assessable_base * dec(0.30)).round_dp(2);
    let retirement_cap = d500k;
    let remaining_after_pvd = (retirement_cap - pvd_total).max(Decimal::ZERO);

    let rmf_max_quota = thirty_pct_income.min(remaining_after_pvd).round_dp(2);
    let rmf_used = dec_non_neg(portfolio.rmf_amount)
        .min(rmf_max_quota)
        .round_dp(2);

    let ssf_cap = if rules.ssf_enabled {
        thirty_pct_income
            .min(dec_non_neg(rules.ssf_max))
            .round_dp(2)
    } else {
        Decimal::ZERO
    };
    let ssf_used = dec_non_neg(portfolio.ssf_amount)
        .min(ssf_cap)
        .min((remaining_after_pvd - rmf_used).max(Decimal::ZERO))
        .round_dp(2);

    let pension_max = (total_assessable_base * dec(0.15))
        .min(Decimal::from(200_000))
        .min((remaining_after_pvd - rmf_used - ssf_used).max(Decimal::ZERO))
        .round_dp(2);
    let pension_used = dec_non_neg(profile.pension_insurance)
        .min(pension_max)
        .round_dp(2);
    let nsf_used = dec_non_neg(profile.nsf_contribution)
        .min(Decimal::from(30_000))
        .min((remaining_after_pvd - rmf_used - ssf_used - pension_used).max(Decimal::ZERO))
        .round_dp(2);

    // ThaiESG (สูงสุด 30% ไม่เกิน 300,000) และ ThaiESGX (วงเงินแยก 30% ไม่เกิน 300,000 ในปี 2025)
    let thai_esg_max_quota = thirty_pct_income
        .min(dec_non_neg(rules.thai_esg_max))
        .round_dp(2);
    let thai_esg_used = dec_non_neg(portfolio.thai_esg_amount)
        .min(thai_esg_max_quota)
        .round_dp(2);

    let thai_esgx_used = if rules.thai_esgx_enabled {
        let esgx_cap = thirty_pct_income
            .min(dec_non_neg(rules.thai_esgx_max))
            .round_dp(2);
        dec_non_neg(profile.thai_esgx).min(esgx_cap).round_dp(2)
    } else {
        Decimal::ZERO
    };

    let pregnancy = dec_non_neg(profile.pregnancy_childbirth).min(Decimal::from(60_000));
    let social_ent = dec_non_neg(profile.social_enterprise).min(d100k);
    let home_build = if rules.home_construction_enabled {
        dec_non_neg(profile.home_construction).min(dec_non_neg(rules.home_construction_max))
    } else {
        Decimal::ZERO
    };
    let art_buy = if rules.art_purchase_enabled {
        dec_non_neg(profile.art_purchase).min(dec_non_neg(rules.art_purchase_max))
    } else {
        Decimal::ZERO
    };

    let personal_and_other = (personal
        + spouse
        + child
        + parent
        + disabled
        + parent_health
        + life_plus_health
        + sso
        + nsf_used
        + home_interest
        + pregnancy
        + political_party
        + social_ent
        + easy_e_receipt
        + home_build
        + art_buy
        + domestic_travel
        + pension_used
        + thai_esgx_used
        + dec_non_neg(profile.other_deduction))
    .round_dp(2);

    let portfolio_fund_deduction = (rmf_used + ssf_used + thai_esg_used).round_dp(2);
    let total_allowances = (pvd_under_10k + personal_and_other + portfolio_fund_deduction).round_dp(2);

    let before_donation = (income_after_expense - total_allowances).max(Decimal::ZERO);
    let ten_pct = dec(0.10);
    let edu_2x = (dec_non_neg(profile.donation_education_2x) * Decimal::from(2))
        .min(before_donation * ten_pct)
        .round_dp(2);
    let after_edu = (before_donation - edu_2x).max(Decimal::ZERO);
    let gen_don = dec_non_neg(profile.donation_general)
        .min(after_edu * ten_pct)
        .round_dp(2);
    let donation_deduction = (edu_2x + gen_don).round_dp(2);

    let net_taxable_income = (after_edu - gen_don).max(Decimal::ZERO).round_dp(2);
    let (calculated_tax, marginal_rate, brackets) =
        compute_progressive_brackets_dec(net_taxable_income);

    let min_tax_40_2 = if income_40_2 >= Decimal::from(120_000) {
        let m = (income_40_2 * dec(0.005)).round_dp(2);
        if m > Decimal::from(5_000) { m } else { Decimal::ZERO }
    } else {
        Decimal::ZERO
    };

    let tax_payable = calculated_tax.max(min_tax_40_2).round_dp(2);
    let total_tax_withheld =
        (dec_non_neg(totals.tax_withheld) + dec_non_neg(profile.tax_withheld_40_2)).round_dp(2);
    let net_tax_due_or_refund = (tax_payable - total_tax_withheld).round_dp(2);

    let retirement_used = (pvd_total + rmf_used + ssf_used + pension_used + nsf_used).round_dp(2);
    let quotas = TaxQuotaSummary {
        rmf_max_quota: dec_to_f64(rmf_max_quota),
        rmf_used: dec_to_f64(rmf_used),
        rmf_remaining: dec_to_f64((rmf_max_quota - rmf_used).max(Decimal::ZERO)),
        thai_esg_max_quota: dec_to_f64(thai_esg_max_quota),
        thai_esg_used: dec_to_f64(thai_esg_used),
        thai_esg_remaining: dec_to_f64((thai_esg_max_quota - thai_esg_used).max(Decimal::ZERO)),
        retirement_bucket_cap: dec_to_f64(retirement_cap),
        retirement_bucket_used: dec_to_f64(retirement_used),
        retirement_bucket_remaining: dec_to_f64((retirement_cap - retirement_used).max(Decimal::ZERO)),
    };

    let result = TaxCalculationResult {
        income_40_1_gross: dec_to_f64(income_40_1_gross),
        pvd_exempt_over_10k: dec_to_f64(pvd_over_10k),
        income_40_2: dec_to_f64(income_40_2),
        assessable_income_after_pvd: dec_to_f64(assessable_after_pvd),
        standard_expense_deduction: dec_to_f64(standard_expense),
        income_after_expense: dec_to_f64(income_after_expense),
        pvd_allowance_up_to_10k: dec_to_f64(pvd_under_10k),
        sso_used: dec_to_f64(sso),
        personal_and_other_allowances: dec_to_f64(personal_and_other),
        portfolio_tax_fund_deduction: dec_to_f64(portfolio_fund_deduction),
        total_allowances: dec_to_f64(total_allowances),
        income_before_donation: dec_to_f64(before_donation),
        donation_edu_2x_used: dec_to_f64(edu_2x),
        donation_general_used: dec_to_f64(gen_don),
        donation_deduction: dec_to_f64(donation_deduction),
        net_taxable_income: dec_to_f64(net_taxable_income),
        marginal_rate_percent: dec_to_f64(marginal_rate),
        calculated_tax: dec_to_f64(calculated_tax),
        min_tax_40_2: dec_to_f64(min_tax_40_2),
        tax_payable: dec_to_f64(tax_payable),
        total_tax_withheld: dec_to_f64(total_tax_withheld),
        net_tax_due_or_refund: dec_to_f64(net_tax_due_or_refund),
        brackets,
    };

    (result, quotas)
}

async fn load_payroll_records_for_year(
    pool: &DbPool,
    user_id: &str,
    tax_year: i32,
) -> Result<Vec<PayrollRecord>, sqlx::Error> {
    let rows = sqlx::query(
        r#"
        SELECT id, user_id, tax_year, pay_month, employer_name, gross_salary, bonus,
               other_income, tax_withheld, social_security, pvd_employee, pvd_employer,
               other_deductions, net_pay, line_items_json, source_type, note, updated_at
        FROM payroll_records
        WHERE user_id = ?1 AND tax_year = ?2
        ORDER BY pay_month ASC
        "#,
    )
    .bind(user_id)
    .bind(tax_year)
    .fetch_all(pool)
    .await?;

    Ok(rows
        .into_iter()
        .map(|r| PayrollRecord {
            id: r.get("id"),
            user_id: r.get("user_id"),
            tax_year: r.get("tax_year"),
            pay_month: r.get("pay_month"),
            employer_name: r.get("employer_name"),
            gross_salary: r.get("gross_salary"),
            bonus: r.get("bonus"),
            other_income: r.get("other_income"),
            tax_withheld: r.get("tax_withheld"),
            social_security: r.get("social_security"),
            pvd_employee: r.get("pvd_employee"),
            pvd_employer: r.get("pvd_employer"),
            other_deductions: r.get("other_deductions"),
            net_pay: r.get("net_pay"),
            line_items_json: r.get("line_items_json"),
            source_type: r.get("source_type"),
            note: r.get("note"),
            updated_at: r.get("updated_at"),
        })
        .collect())
}

async fn load_or_default_tax_profile(
    pool: &DbPool,
    user_id: &str,
    tax_year: i32,
) -> Result<TaxProfile, sqlx::Error> {
    let row = sqlx::query(
        r#"
        SELECT user_id, tax_year, income_40_2, tax_withheld_40_2, personal_allowance,
               spouse_allowance, child_allowance, parent_allowance, disabled_allowance,
               parent_health_insurance, life_insurance, health_insurance, pension_insurance,
               home_loan_interest, political_party_donation, easy_e_receipt,
               domestic_travel_allowance, donation_general, donation_education_2x,
               other_deduction, nsf_contribution, pregnancy_childbirth, social_enterprise,
               thai_esgx, home_construction, art_purchase, annualize_projection
        FROM tax_profiles
        WHERE user_id = ?1 AND tax_year = ?2
        LIMIT 1
        "#,
    )
    .bind(user_id)
    .bind(tax_year)
    .fetch_optional(pool)
    .await?;

    Ok(match row {
        Some(r) => {
            let ann: i64 = r.get("annualize_projection");
            TaxProfile {
                user_id: r.get("user_id"),
                tax_year: r.get("tax_year"),
                income_40_2: r.get("income_40_2"),
                tax_withheld_40_2: r.get("tax_withheld_40_2"),
                personal_allowance: r.get("personal_allowance"),
                spouse_allowance: r.get("spouse_allowance"),
                child_allowance: r.get("child_allowance"),
                parent_allowance: r.get("parent_allowance"),
                disabled_allowance: r.get("disabled_allowance"),
                parent_health_insurance: r.get("parent_health_insurance"),
                life_insurance: r.get("life_insurance"),
                health_insurance: r.get("health_insurance"),
                pension_insurance: r.get("pension_insurance"),
                home_loan_interest: r.get("home_loan_interest"),
                political_party_donation: r.get("political_party_donation"),
                easy_e_receipt: r.get("easy_e_receipt"),
                domestic_travel_allowance: r.get("domestic_travel_allowance"),
                donation_general: r.get("donation_general"),
                donation_education_2x: r.get("donation_education_2x"),
                other_deduction: r.get("other_deduction"),
                nsf_contribution: r.get("nsf_contribution"),
                pregnancy_childbirth: r.get("pregnancy_childbirth"),
                social_enterprise: r.get("social_enterprise"),
                thai_esgx: r.get("thai_esgx"),
                home_construction: r.get("home_construction"),
                art_purchase: r.get("art_purchase"),
                annualize_projection: ann != 0,
            }
        }
        None => TaxProfile::default_for(user_id, tax_year),
    })
}

async fn load_portfolio_tax_purchases(
    pool: &DbPool,
    user_id: &str,
    tax_year: i32,
) -> PortfolioTaxPurchases {
    let start_date = format!("{:04}-01-01", tax_year);
    let end_date = format!("{:04}-12-31", tax_year);

    let rows = sqlx::query(
        r#"
        SELECT t.proj_id, t.fund_abbr, t.total_amount,
               COALESCE(
                   (SELECT m.tax_type FROM fund_metadata m
                    WHERE m.proj_id = t.proj_id
                      AND (m.fund_class_name = COALESCE(t.fund_abbr, '') OR m.fund_class_name = 'main')
                    LIMIT 1),
                   ''
               ) AS meta_tax_type
        FROM transactions t
        WHERE t.user_id = ?1
          AND UPPER(t.trans_type) = 'BUY'
          AND t.trans_date >= ?2
          AND t.trans_date <= ?3
        "#,
    )
    .bind(user_id)
    .bind(&start_date)
    .bind(&end_date)
    .fetch_all(pool)
    .await
    .unwrap_or_default();

    let mut out = PortfolioTaxPurchases {
        rmf_amount: 0.0,
        thai_esg_amount: 0.0,
        ssf_amount: 0.0,
    };

    for row in rows {
        let proj_id: String = row.get("proj_id");
        let fund_abbr: Option<String> = row.get("fund_abbr");
        let total_amount_str: String = row.get("total_amount");
        let meta_tax_type: String = row.get("meta_tax_type");
        let amt: f64 = total_amount_str.parse().unwrap_or(0.0);
        if amt <= 0.0 {
            continue;
        }

        let combined = format!(
            "{} {} {}",
            meta_tax_type.to_uppercase(),
            fund_abbr.unwrap_or_default().to_uppercase(),
            proj_id.to_uppercase()
        );

        if combined.contains("THAIESG") || combined.contains("THAI ESG") {
            out.thai_esg_amount += amt;
        } else if combined.contains("RMF") {
            out.rmf_amount += amt;
        } else if combined.contains("SSF") {
            out.ssf_amount += amt;
        }
    }

    out.rmf_amount = round2(out.rmf_amount);
    out.thai_esg_amount = round2(out.thai_esg_amount);
    out.ssf_amount = round2(out.ssf_amount);
    out
}

/// POST /api/payroll/parse
/// วิเคราะห์สลิปเงินเดือน (PDF หรือรูปภาพ PNG/JPG หรือข้อความ) แบบ General ด้วย Gemini โดยไม่บันทึกไฟล์ลงดิสก์
pub async fn parse_payroll_slip(
    State(state): State<Arc<AppState>>,
    _auth: AuthUser,
    Json(payload): Json<ParsePayrollRequest>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    if state.gemini_api_key.is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            "GEMINI_API_KEY is not configured on the server.".to_string(),
        ));
    }

    let system_instructions = r#"You are a precision general payroll slip parser supporting Thai and English payslips from ANY employer/company.
Extract monthly salary and deduction fields into a strict JSON object.
RULES:
1. pay_month: 'YYYY-MM' in Common Era (CE). Convert Buddhist Era years (e.g. 2569 -> 2026, 2568 -> 2025). If Pay Date is 27/11/2569, pay_month is '2026-11'.
2. employer_name: Company/Employer name or null.
3. gross_salary: Monthly base salary (เงินเดือน / Base Salary) for THIS month (NOT YTD cumulative).
4. bonus: Bonus paid in THIS month (โบนัส / Bonus), else 0.
5. other_income: Sum of all other taxable monthly income items for THIS month (OT, allowance, BYOD, commission, shift, etc.), else 0.
6. tax_withheld: Monthly income tax withheld (ภาษีหัก ณ ที่จ่าย / Withholding Tax) for THIS month (NOT YTD 'Collect taxes'), else 0.
7. social_security: Monthly employee Social Security contribution (ประกันสังคม / SSO) for THIS month (NOT YTD 'TT-SSF'), else 0.
8. pvd_employee: Monthly employee Provident Fund contribution (กองทุนสำรองเลี้ยงชีพ-พนักงาน / PVD Employee) for THIS month (NOT YTD), else 0.
9. pvd_employer: Monthly employer PVD contribution if shown, else 0.
10. other_deductions: Monthly non-tax-deductible post-tax deductions (e.g. housing loan / GHB / ธอส., coop, student loan), else 0.
11. net_pay: Net payment (Total Payment / Net Pay) for THIS month.
12. line_items: Array of { "label": string, "category": "INCOME"|"TAX"|"PVD"|"SSO"|"DEDUCTION", "amount": number } for monthly line items.

Return ONLY valid JSON matching:
{
  "pay_month": "YYYY-MM",
  "employer_name": string | null,
  "gross_salary": number,
  "bonus": number,
  "other_income": number,
  "tax_withheld": number,
  "social_security": number,
  "pvd_employee": number,
  "pvd_employer": number,
  "other_deductions": number,
  "net_pay": number,
  "line_items": [{ "label": string, "category": string, "amount": number }]
}"#;

    let mut parts = Vec::new();
    if let Some(ref pdf_b64) = payload.pdf_base64
        && !pdf_b64.trim().is_empty()
    {
        parts.push(serde_json::json!({
            "inlineData": {
                "mimeType": "application/pdf",
                "data": pdf_b64.trim()
            }
        }));
    }
    if let Some(ref img_b64) = payload.image_base64
        && !img_b64.trim().is_empty()
    {
        let mime = payload
            .mime_type
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("image/png");
        parts.push(serde_json::json!({
            "inlineData": {
                "mimeType": mime,
                "data": img_b64.trim()
            }
        }));
    }
    if let Some(ref txt) = payload.text
        && !txt.trim().is_empty()
    {
        parts.push(serde_json::json!({ "text": txt.trim() }));
    }

    if parts.is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            "No payslip text, PDF, or image provided.".to_string(),
        ));
    }

    let model = std::env::var("GEMINI_MODEL").unwrap_or_else(|_| "gemini-flash-latest".to_string());
    let url = format!(
        "https://generativelanguage.googleapis.com/v1beta/models/{}:generateContent",
        model
    );

    let request_body = serde_json::json!({
        "systemInstruction": { "parts": [{ "text": system_instructions }] },
        "contents": [{ "parts": parts }],
        "generationConfig": {
            "responseMimeType": "application/json",
            "thinkingConfig": { "thinkingBudget": 0 }
        }
    });

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(45))
        .build()
        .unwrap_or_else(|_| reqwest::Client::new());
    let res = client
        .post(&url)
        .header("x-goog-api-key", &state.gemini_api_key)
        .json(&request_body)
        .send()
        .await
        .map_err(|e| {
            let msg = format!("Gemini request failed: {}", e);
            tracing::error!("[PayrollParse] {}", msg);
            sentry::capture_message(&msg, sentry::Level::Error);
            (StatusCode::BAD_GATEWAY, msg)
        })?;

    if !res.status().is_success() {
        let status = res.status();
        let err_body = res.text().await.unwrap_or_default();
        let msg = format!("Gemini error ({}): {}", status, err_body);
        tracing::error!("[PayrollParse] {}", msg);
        sentry::capture_message(&msg, sentry::Level::Error);
        return Err((StatusCode::BAD_GATEWAY, msg));
    }

    let resp_json: serde_json::Value = res.json().await.map_err(|e| {
        let msg = format!("Failed to decode Gemini response JSON: {}", e);
        tracing::error!("[PayrollParse] {}", msg);
        sentry::capture_message(&msg, sentry::Level::Error);
        (StatusCode::INTERNAL_SERVER_ERROR, msg)
    })?;

    let raw_text = resp_json["candidates"][0]["content"]["parts"][0]["text"]
        .as_str()
        .unwrap_or("{}");

    let cleaned = raw_text
        .trim()
        .trim_start_matches("```json")
        .trim_start_matches("```")
        .trim_end_matches("```")
        .trim();

    let draft: ParsedPayrollDraft = serde_json::from_str(cleaned).map_err(|e| {
        let msg = format!("Failed to parse Gemini JSON: {} ({})", e, cleaned);
        tracing::error!("[PayrollParse] {}", msg);
        sentry::capture_message(&msg, sentry::Level::Error);
        (StatusCode::UNPROCESSABLE_ENTITY, msg)
    })?;

    Ok(Json(serde_json::json!({
        "success": true,
        "draft": draft,
        "usage": {
            "prompt_tokens": resp_json["usageMetadata"]["promptTokenCount"].as_u64().unwrap_or(0),
            "candidates_tokens": resp_json["usageMetadata"]["candidatesTokenCount"].as_u64().unwrap_or(0),
            "total_tokens": resp_json["usageMetadata"]["totalTokenCount"].as_u64().unwrap_or(0),
        }
    })))
}

/// GET /api/payroll/records?year=2026
pub async fn get_payroll_records(
    auth: AuthUser,
    Query(query): Query<YearQuery>,
    State(state): State<Arc<AppState>>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let year = query.year.unwrap_or(2026);
    let records = load_payroll_records_for_year(&state.pool, &auth.user_id, year)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    let totals = summarize_payroll_records(&records, false);
    Ok(Json(serde_json::json!({
        "tax_year": year,
        "records": records,
        "totals": totals,
    })))
}

/// POST /api/payroll/records
pub async fn upsert_payroll_record(
    auth: AuthUser,
    State(state): State<Arc<AppState>>,
    Json(payload): Json<UpsertPayrollRecordRequest>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let tax_year = parse_tax_year_from_pay_month(&payload.pay_month).ok_or_else(|| {
        (
            StatusCode::BAD_REQUEST,
            "Invalid pay_month format (expected YYYY-MM)".to_string(),
        )
    })?;

    let id = Uuid::new_v4().to_string();
    let line_items_json = payload
        .line_items
        .as_ref()
        .and_then(|items| serde_json::to_string(items).ok());
    let source_type = payload.source_type.unwrap_or_else(|| "MANUAL".to_string());

    sqlx::query(
        r#"
        INSERT INTO payroll_records (
            id, user_id, tax_year, pay_month, employer_name,
            gross_salary, bonus, other_income, tax_withheld, social_security,
            pvd_employee, pvd_employer, other_deductions, net_pay,
            line_items_json, source_type, note, updated_at
        ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, CURRENT_TIMESTAMP)
        ON CONFLICT(user_id, pay_month) DO UPDATE SET
            tax_year = excluded.tax_year,
            employer_name = excluded.employer_name,
            gross_salary = excluded.gross_salary,
            bonus = excluded.bonus,
            other_income = excluded.other_income,
            tax_withheld = excluded.tax_withheld,
            social_security = excluded.social_security,
            pvd_employee = excluded.pvd_employee,
            pvd_employer = excluded.pvd_employer,
            other_deductions = excluded.other_deductions,
            net_pay = excluded.net_pay,
            line_items_json = COALESCE(excluded.line_items_json, payroll_records.line_items_json),
            source_type = excluded.source_type,
            note = excluded.note,
            updated_at = CURRENT_TIMESTAMP
        "#,
    )
    .bind(&id)
    .bind(&auth.user_id)
    .bind(tax_year)
    .bind(payload.pay_month.trim())
    .bind(&payload.employer_name)
    .bind(payload.gross_salary)
    .bind(payload.bonus)
    .bind(payload.other_income)
    .bind(payload.tax_withheld)
    .bind(payload.social_security)
    .bind(payload.pvd_employee)
    .bind(payload.pvd_employer)
    .bind(payload.other_deductions)
    .bind(payload.net_pay)
    .bind(&line_items_json)
    .bind(&source_type)
    .bind(&payload.note)
    .execute(&state.pool)
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    Ok(Json(
        serde_json::json!({ "success": true, "pay_month": payload.pay_month }),
    ))
}

/// PUT /api/payroll/records/{id}
pub async fn update_payroll_record(
    auth: AuthUser,
    Path(id): Path<String>,
    State(state): State<Arc<AppState>>,
    Json(payload): Json<UpsertPayrollRecordRequest>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let trimmed_month = payload.pay_month.trim().to_string();
    let tax_year = parse_tax_year_from_pay_month(&trimmed_month).ok_or_else(|| {
        (
            StatusCode::BAD_REQUEST,
            "Invalid pay_month format (expected YYYY-MM)".to_string(),
        )
    })?;

    // Check if another row for this user already occupies the target pay_month
    let conflict: Option<(String,)> = sqlx::query_as(
        "SELECT id FROM payroll_records WHERE user_id = ?1 AND pay_month = ?2 AND id != ?3 LIMIT 1",
    )
    .bind(&auth.user_id)
    .bind(&trimmed_month)
    .bind(&id)
    .fetch_optional(&state.pool)
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    if conflict.is_some() {
        return Err((
            StatusCode::CONFLICT,
            format!("Payroll record for {} already exists", trimmed_month),
        ));
    }

    let line_items_json = payload
        .line_items
        .as_ref()
        .and_then(|items| serde_json::to_string(items).ok());

    let res = sqlx::query(
        r#"
        UPDATE payroll_records SET
            tax_year = ?1,
            pay_month = ?2,
            employer_name = ?3,
            gross_salary = ?4,
            bonus = ?5,
            other_income = ?6,
            tax_withheld = ?7,
            social_security = ?8,
            pvd_employee = ?9,
            pvd_employer = ?10,
            other_deductions = ?11,
            net_pay = ?12,
            line_items_json = COALESCE(?13, line_items_json),
            source_type = COALESCE(?14, source_type),
            note = ?15,
            updated_at = CURRENT_TIMESTAMP
        WHERE id = ?16 AND user_id = ?17
        "#,
    )
    .bind(tax_year)
    .bind(&trimmed_month)
    .bind(&payload.employer_name)
    .bind(payload.gross_salary)
    .bind(payload.bonus)
    .bind(payload.other_income)
    .bind(payload.tax_withheld)
    .bind(payload.social_security)
    .bind(payload.pvd_employee)
    .bind(payload.pvd_employer)
    .bind(payload.other_deductions)
    .bind(payload.net_pay)
    .bind(&line_items_json)
    .bind(&payload.source_type)
    .bind(&payload.note)
    .bind(&id)
    .bind(&auth.user_id)
    .execute(&state.pool)
    .await
    .map_err(|e| map_payroll_update_error(e, &trimmed_month))?;

    if res.rows_affected() == 0 {
        return Err((
            StatusCode::NOT_FOUND,
            "Payroll record not found".to_string(),
        ));
    }

    Ok(Json(
        serde_json::json!({ "success": true, "id": id, "pay_month": trimmed_month }),
    ))
}

fn map_payroll_update_error(err: sqlx::Error, pay_month: &str) -> (StatusCode, String) {
    let msg = err.to_string();
    if msg.contains("UNIQUE constraint failed") {
        (
            StatusCode::CONFLICT,
            format!("Payroll record for {} already exists", pay_month),
        )
    } else {
        (StatusCode::INTERNAL_SERVER_ERROR, msg)
    }
}

/// DELETE /api/payroll/records/{id}
pub async fn delete_payroll_record(
    auth: AuthUser,
    Path(id): Path<String>,
    State(state): State<Arc<AppState>>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    sqlx::query("DELETE FROM payroll_records WHERE id = ?1 AND user_id = ?2")
        .bind(&id)
        .bind(&auth.user_id)
        .execute(&state.pool)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    Ok(Json(serde_json::json!({ "success": true })))
}

/// PUT /api/tax/profile/{year}
pub async fn update_tax_profile(
    auth: AuthUser,
    Path(year): Path<i32>,
    State(state): State<Arc<AppState>>,
    Json(payload): Json<UpdateTaxProfileRequest>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let id = Uuid::new_v4().to_string();
    let ann_int: i64 = if payload.annualize_projection { 1 } else { 0 };

    sqlx::query(
        r#"
        INSERT INTO tax_profiles (
            id, user_id, tax_year, income_40_2, tax_withheld_40_2, personal_allowance,
            spouse_allowance, child_allowance, parent_allowance, disabled_allowance,
            parent_health_insurance, life_insurance, health_insurance, pension_insurance,
            home_loan_interest, political_party_donation, easy_e_receipt,
            domestic_travel_allowance, donation_general, donation_education_2x,
            other_deduction, nsf_contribution, pregnancy_childbirth, social_enterprise,
            thai_esgx, home_construction, art_purchase, annualize_projection, updated_at
        ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22, ?23, ?24, ?25, ?26, ?27, ?28, CURRENT_TIMESTAMP)
        ON CONFLICT(user_id, tax_year) DO UPDATE SET
            income_40_2 = excluded.income_40_2,
            tax_withheld_40_2 = excluded.tax_withheld_40_2,
            personal_allowance = excluded.personal_allowance,
            spouse_allowance = excluded.spouse_allowance,
            child_allowance = excluded.child_allowance,
            parent_allowance = excluded.parent_allowance,
            disabled_allowance = excluded.disabled_allowance,
            parent_health_insurance = excluded.parent_health_insurance,
            life_insurance = excluded.life_insurance,
            health_insurance = excluded.health_insurance,
            pension_insurance = excluded.pension_insurance,
            home_loan_interest = excluded.home_loan_interest,
            political_party_donation = excluded.political_party_donation,
            easy_e_receipt = excluded.easy_e_receipt,
            domestic_travel_allowance = excluded.domestic_travel_allowance,
            donation_general = excluded.donation_general,
            donation_education_2x = excluded.donation_education_2x,
            other_deduction = excluded.other_deduction,
            nsf_contribution = excluded.nsf_contribution,
            pregnancy_childbirth = excluded.pregnancy_childbirth,
            social_enterprise = excluded.social_enterprise,
            thai_esgx = excluded.thai_esgx,
            home_construction = excluded.home_construction,
            art_purchase = excluded.art_purchase,
            annualize_projection = excluded.annualize_projection,
            updated_at = CURRENT_TIMESTAMP
        "#,
    )
    .bind(&id)
    .bind(&auth.user_id)
    .bind(year)
    .bind(payload.income_40_2)
    .bind(payload.tax_withheld_40_2)
    .bind(payload.personal_allowance)
    .bind(payload.spouse_allowance)
    .bind(payload.child_allowance)
    .bind(payload.parent_allowance)
    .bind(payload.disabled_allowance)
    .bind(payload.parent_health_insurance)
    .bind(payload.life_insurance)
    .bind(payload.health_insurance)
    .bind(payload.pension_insurance)
    .bind(payload.home_loan_interest)
    .bind(payload.political_party_donation)
    .bind(payload.easy_e_receipt)
    .bind(payload.domestic_travel_allowance)
    .bind(payload.donation_general)
    .bind(payload.donation_education_2x)
    .bind(payload.other_deduction)
    .bind(payload.nsf_contribution)
    .bind(payload.pregnancy_childbirth)
    .bind(payload.social_enterprise)
    .bind(payload.thai_esgx)
    .bind(payload.home_construction)
    .bind(payload.art_purchase)
    .bind(ann_int)
    .execute(&state.pool)
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    Ok(Json(
        serde_json::json!({ "success": true, "tax_year": year }),
    ))
}

fn summarize_payroll_records(records: &[PayrollRecord], annualize: bool) -> PayrollYtdTotals {
    let mut totals = PayrollYtdTotals::default();
    for r in records {
        totals.gross_salary += r.gross_salary;
        totals.bonus += r.bonus;
        totals.other_income += r.other_income;
        totals.tax_withheld += r.tax_withheld;
        totals.social_security += r.social_security;
        totals.pvd_employee += r.pvd_employee;
        totals.pvd_employer += r.pvd_employer;
        totals.other_deductions += r.other_deductions;
        totals.net_pay += r.net_pay;
    }

    if annualize && !records.is_empty() && records.len() < 12 {
        let missing_months = (12 - records.len()) as f64;
        if let Some(latest) = records.last() {
            totals.gross_salary += latest.gross_salary * missing_months;
            totals.other_income += latest.other_income * missing_months;
            totals.tax_withheld += latest.tax_withheld * missing_months;
            totals.social_security += latest.social_security * missing_months;
            totals.pvd_employee += latest.pvd_employee * missing_months;
            totals.pvd_employer += latest.pvd_employer * missing_months;
            totals.other_deductions += latest.other_deductions * missing_months;
            totals.net_pay += latest.net_pay * missing_months;
        }
    }

    totals.gross_salary = round2(totals.gross_salary);
    totals.bonus = round2(totals.bonus);
    totals.other_income = round2(totals.other_income);
    totals.total_income_40_1 = round2(totals.gross_salary + totals.bonus + totals.other_income);
    totals.tax_withheld = round2(totals.tax_withheld);
    totals.social_security = round2(totals.social_security);
    totals.pvd_employee = round2(totals.pvd_employee);
    totals.pvd_employer = round2(totals.pvd_employer);
    totals.other_deductions = round2(totals.other_deductions);
    totals.net_pay = round2(totals.net_pay);
    totals
}

/// GET /api/tax/summary?year=2026
pub async fn get_tax_summary(
    auth: AuthUser,
    Query(query): Query<YearQuery>,
    State(state): State<Arc<AppState>>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let year = query.year.unwrap_or(2026);
    let records = load_payroll_records_for_year(&state.pool, &auth.user_id, year)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    let profile = load_or_default_tax_profile(&state.pool, &auth.user_id, year)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    let use_projection = query.project.unwrap_or(profile.annualize_projection);
    let extra_bonus = query.expected_bonus.unwrap_or(0.0).max(0.0);
    let mut totals = summarize_payroll_records(&records, use_projection);
    if extra_bonus > 0.0 {
        totals.bonus = round2(totals.bonus + extra_bonus);
        totals.total_income_40_1 = round2(totals.gross_salary + totals.bonus + totals.other_income);
    }
    let portfolio_purchases = load_portfolio_tax_purchases(&state.pool, &auth.user_id, year).await;

    let empty_portfolio = PortfolioTaxPurchases {
        rmf_amount: 0.0,
        thai_esg_amount: 0.0,
        ssf_amount: 0.0,
    };

    let (income_tax_baseline, _) = calculate_thai_pit(&totals, &profile, &empty_portfolio);
    let (with_portfolio, quotas) = calculate_thai_pit(&totals, &profile, &portfolio_purchases);

    let is_projected = use_projection && !records.is_empty() && records.len() < 12;
    let projected_months_added = if is_projected { 12 - records.len() } else { 0 };

    Ok(Json(TaxSummaryResponse {
        tax_year: year,
        months_recorded: records.len(),
        is_projected,
        projected_months_added,
        expected_bonus: round2(extra_bonus),
        rules: TaxYearRules::for_year(year),
        payroll_totals: totals,
        profile,
        portfolio_purchases,
        income_tax_baseline,
        with_portfolio,
        quotas,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_thai_pit_matches_real_2568_pnd90_pvd_split() {
        // อ้างอิงตัวเลขจริงจาก ภ.ง.ด.90 ปีภาษี 2568:
        // 40(1) = 875,438, PVD = 46,020 (เกิน 10k = 36,020, ไม่เกิน 10k = 10,000), 40(2) = 60,000
        let totals = PayrollYtdTotals {
            gross_salary: 875_438.0,
            total_income_40_1: 875_438.0,
            tax_withheld: 51_563.0,
            social_security: 9_000.0,
            pvd_employee: 46_020.0,
            ..Default::default()
        };
        let mut profile = TaxProfile::default_for("u1", 2025);
        profile.income_40_2 = 60_000.0;
        profile.tax_withheld_40_2 = 1_800.0;
        profile.parent_allowance = 60_000.0;
        profile.disabled_allowance = 60_000.0;
        profile.life_insurance = 38_496.0;
        profile.health_insurance = 25_000.0;
        profile.home_loan_interest = 78_499.28;
        profile.easy_e_receipt = 20_857.66;
        profile.domestic_travel_allowance = 1_399.0;

        let portfolio = PortfolioTaxPurchases {
            rmf_amount: 0.0,
            thai_esg_amount: 0.0,
            ssf_amount: 0.0,
        };

        let (res, _quotas) = calculate_thai_pit(&totals, &profile, &portfolio);

        assert!((res.pvd_exempt_over_10k - 36_020.0).abs() < 0.01);
        assert!((res.pvd_allowance_up_to_10k - 10_000.0).abs() < 0.01);
        assert!((res.income_after_expense - 799_418.0).abs() < 0.01);
        assert!((res.total_allowances - 363_251.94).abs() < 0.01);
        assert!((res.net_taxable_income - 436_166.06).abs() < 0.01);
        assert!((res.tax_payable - 21_116.61).abs() < 0.02);
        assert!((res.net_tax_due_or_refund - (-32_246.39)).abs() < 0.02);
    }

    #[test]
    fn test_portfolio_rmf_and_thaiesg_quotas_and_caps() {
        let totals = PayrollYtdTotals {
            gross_salary: 1_000_000.0,
            total_income_40_1: 1_000_000.0,
            pvd_employee: 100_000.0,
            social_security: 10_500.0,
            ..Default::default()
        };
        let profile = TaxProfile::default_for("u1", 2026);
        let portfolio = PortfolioTaxPurchases {
            rmf_amount: 200_000.0,
            thai_esg_amount: 150_000.0,
            ssf_amount: 50_000.0, // ปี 2026 ไม่มี SSF แล้ว ต้องไม่นำมาหัก
        };

        let (res, quotas) = calculate_thai_pit(&totals, &profile, &portfolio);
        assert!((quotas.rmf_max_quota - 300_000.0).abs() < 0.01);
        assert!((quotas.thai_esg_max_quota - 300_000.0).abs() < 0.01);
        assert!((res.portfolio_tax_fund_deduction - 350_000.0).abs() < 0.01);
    }

    #[tokio::test]
    async fn test_update_payroll_record_changes_month_without_duplicate_and_detects_conflict() {
        let pool = sqlx::sqlite::SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .expect("in-memory sqlite");

        sqlx::query(
            r#"
            CREATE TABLE payroll_records (
                id TEXT PRIMARY KEY,
                user_id TEXT NOT NULL,
                tax_year INTEGER NOT NULL,
                pay_month TEXT NOT NULL,
                employer_name TEXT,
                gross_salary REAL NOT NULL DEFAULT 0,
                bonus REAL NOT NULL DEFAULT 0,
                other_income REAL NOT NULL DEFAULT 0,
                tax_withheld REAL NOT NULL DEFAULT 0,
                social_security REAL NOT NULL DEFAULT 0,
                pvd_employee REAL NOT NULL DEFAULT 0,
                pvd_employer REAL NOT NULL DEFAULT 0,
                other_deductions REAL NOT NULL DEFAULT 0,
                net_pay REAL NOT NULL DEFAULT 0,
                line_items_json TEXT,
                source_type TEXT NOT NULL DEFAULT 'PDF',
                note TEXT,
                created_at DATETIME DEFAULT CURRENT_TIMESTAMP,
                updated_at DATETIME DEFAULT CURRENT_TIMESTAMP,
                UNIQUE(user_id, pay_month)
            );
            "#,
        )
        .execute(&pool)
        .await
        .expect("create table");

        sqlx::query("INSERT INTO payroll_records (id, user_id, tax_year, pay_month, gross_salary, source_type) VALUES ('rec-1', 'u1', 2026, '2026-03', 60000, 'PDF'), ('rec-2', 'u1', 2026, '2026-05', 60000, 'PDF')")
            .execute(&pool)
            .await
            .expect("seed");

        // Changing rec-1 from 2026-03 to 2026-04 should keep count = 2 and preserve source_type = 'PDF'
        let state = Arc::new(AppState {
            pool: pool.clone(),
            api_key: String::new(),
            gemini_api_key: String::new(),
            email_sync_pids: Arc::new(tokio::sync::Mutex::new(std::collections::HashMap::new())),
        });
        let auth = AuthUser {
            user_id: "u1".to_string(),
        };
        let payload = UpsertPayrollRecordRequest {
            pay_month: "2026-04".to_string(),
            employer_name: Some("Acme".to_string()),
            gross_salary: 65000.0,
            bonus: 0.0,
            other_income: 0.0,
            tax_withheld: 3000.0,
            social_security: 875.0,
            pvd_employee: 3000.0,
            pvd_employer: 3000.0,
            other_deductions: 0.0,
            net_pay: 58125.0,
            line_items: None,
            source_type: Some("PDF".to_string()),
            note: None,
        };

        let ok = update_payroll_record(
            auth.clone(),
            Path("rec-1".to_string()),
            State(state.clone()),
            Json(payload),
        )
        .await;
        assert!(ok.is_ok());

        let rows: Vec<(String, String, String)> = sqlx::query_as(
            "SELECT id, pay_month, source_type FROM payroll_records ORDER BY pay_month",
        )
        .fetch_all(&pool)
        .await
        .unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0], ("rec-1".to_string(), "2026-04".to_string(), "PDF".to_string()));

        // Moving rec-1 to 2026-05 (occupied by rec-2) must return 409 CONFLICT
        let conflict_payload = UpsertPayrollRecordRequest {
            pay_month: "2026-05".to_string(),
            employer_name: None,
            gross_salary: 65000.0,
            bonus: 0.0,
            other_income: 0.0,
            tax_withheld: 0.0,
            social_security: 0.0,
            pvd_employee: 0.0,
            pvd_employer: 0.0,
            other_deductions: 0.0,
            net_pay: 65000.0,
            line_items: None,
            source_type: Some("PDF".to_string()),
            note: None,
        };
        let err = update_payroll_record(
            auth,
            Path("rec-1".to_string()),
            State(state),
            Json(conflict_payload),
        )
        .await
        .err()
        .expect("should conflict");
        assert_eq!(err.0, StatusCode::CONFLICT);
    }

    #[test]
    fn test_2025_thai_esgx_separate_cap_and_pvd_15pct_cap() {
        let totals = PayrollYtdTotals {
            gross_salary: 2_000_000.0,
            total_income_40_1: 2_000_000.0,
            pvd_employee: 400_000.0, // > 15% of 2M (300k) -> capped at 300k!
            social_security: 9_000.0,
            ..Default::default()
        };
        let mut profile = TaxProfile::default_for("u1", 2025);
        profile.thai_esgx = 300_000.0;
        let portfolio = PortfolioTaxPurchases {
            rmf_amount: 0.0,
            thai_esg_amount: 300_000.0,
            ssf_amount: 0.0,
        };

        let (res, quotas) = calculate_thai_pit(&totals, &profile, &portfolio);
        // PVD capped at 15% = 300,000 => 10,000 in allowances + 290,000 exempt over 10k
        assert!((res.pvd_allowance_up_to_10k - 10_000.0).abs() < 0.01);
        assert!((res.pvd_exempt_over_10k - 290_000.0).abs() < 0.01);
        assert!((quotas.retirement_bucket_used - 300_000.0).abs() < 0.01);
        // Thai ESG (300k) + Thai ESGX (300k) must NOT share a single 300k cap
        assert!((res.portfolio_tax_fund_deduction - 300_000.0).abs() < 0.01);
        assert!(res.personal_and_other_allowances >= 360_000.0); // 60k personal + 300k ESGX + 9k SSO
    }

    #[tokio::test]
    async fn test_concurrent_update_unique_violation_maps_to_409() {
        let pool = sqlx::sqlite::SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .unwrap();
        sqlx::query(
            "CREATE TABLE payroll_records (id TEXT PRIMARY KEY, user_id TEXT NOT NULL, pay_month TEXT NOT NULL, UNIQUE(user_id, pay_month))",
        )
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query("INSERT INTO payroll_records VALUES ('r1', 'u1', '2026-01'), ('r2', 'u1', '2026-02')")
            .execute(&pool)
            .await
            .unwrap();

        let err = sqlx::query("UPDATE payroll_records SET pay_month = '2026-02' WHERE id = 'r1'")
            .execute(&pool)
            .await
            .unwrap_err();
        let (status, msg) = map_payroll_update_error(err, "2026-02");
        assert_eq!(status, StatusCode::CONFLICT);
        assert!(msg.contains("2026-02"));
    }
}
