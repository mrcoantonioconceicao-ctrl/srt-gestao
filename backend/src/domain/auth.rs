use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Coordinator,
    TechnicalStaff,
    Caregiver,
}

impl Role {
    pub fn can_write(self, resource: ProtectedWrite) -> bool {
        match resource {
            ProtectedWrite::Prescription | ProtectedWrite::Pas | ProtectedWrite::Attendance => {
                matches!(self, Self::Coordinator | Self::TechnicalStaff)
            }
            ProtectedWrite::ResidentManagement => {
                matches!(self, Self::Coordinator | Self::TechnicalStaff)
            }
            ProtectedWrite::UserManagement => matches!(self, Self::Coordinator),
            ProtectedWrite::Handover
            | ProtectedWrite::Evolution
            | ProtectedWrite::Administration => true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProtectedWrite {
    Handover,
    Evolution,
    Prescription,
    Administration,
    Pas,
    Attendance,
    ResidentManagement,
    UserManagement,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
pub struct AuthContext {
    pub sub: Uuid,
    pub unit_id: Uuid,
    pub user_name: String,
    pub role: Role,
    pub exp: usize,
}

impl AuthContext {
    pub fn user_id(&self) -> Uuid {
        self.sub
    }
}

pub fn validate_unit_scope(
    authenticated_unit: Uuid,
    requested_unit: Uuid,
) -> Result<(), UnitScopeError> {
    if authenticated_unit == requested_unit {
        Ok(())
    } else {
        Err(UnitScopeError)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnitScopeError;

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::{validate_unit_scope, ProtectedWrite, Role};

    #[test]
    fn rejects_cross_unit_scope() {
        let authenticated = Uuid::from_u128(1);
        assert!(validate_unit_scope(authenticated, authenticated).is_ok());
        assert!(validate_unit_scope(authenticated, Uuid::from_u128(2)).is_err());
    }

    #[test]
    fn caregiver_can_write_care_records_but_not_prescriptions_or_pas() {
        assert!(Role::Caregiver.can_write(ProtectedWrite::Handover));
        assert!(Role::Caregiver.can_write(ProtectedWrite::Evolution));
        assert!(Role::Caregiver.can_write(ProtectedWrite::Administration));
        assert!(!Role::Caregiver.can_write(ProtectedWrite::Prescription));
        assert!(!Role::Caregiver.can_write(ProtectedWrite::Pas));
        assert!(!Role::Caregiver.can_write(ProtectedWrite::Attendance));
        assert!(Role::Coordinator.can_write(ProtectedWrite::Pas));
        assert!(Role::TechnicalStaff.can_write(ProtectedWrite::Attendance));
        assert!(Role::Coordinator.can_write(ProtectedWrite::ResidentManagement));
        assert!(Role::TechnicalStaff.can_write(ProtectedWrite::ResidentManagement));
        assert!(!Role::Caregiver.can_write(ProtectedWrite::ResidentManagement));
        assert!(Role::Coordinator.can_write(ProtectedWrite::UserManagement));
        assert!(!Role::TechnicalStaff.can_write(ProtectedWrite::UserManagement));
        assert!(!Role::Caregiver.can_write(ProtectedWrite::UserManagement));
    }
}
