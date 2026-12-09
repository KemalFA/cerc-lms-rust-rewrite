use cerc_domain::enums::{
    CourseStatus, CurriculumCourseType, CurriculumStatus, Division, EnrollmentStatus, Role,
    SubmissionStatus, SubmissionType, UserCurriculumStatus, UserStatus,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, sqlx::Type)]
#[sqlx(type_name = "\"Role\"", rename_all = "SCREAMING_SNAKE_CASE")]
pub enum DbRole {
    Admin,
    Mentor,
    Member,
    User,
    Guest,
}

impl From<DbRole> for Role {
    fn from(v: DbRole) -> Self {
        match v {
            DbRole::Admin => Self::Admin,
            DbRole::Mentor => Self::Mentor,
            DbRole::Member => Self::Member,
            DbRole::User => Self::User,
            DbRole::Guest => Self::Guest,
        }
    }
}

impl From<Role> for DbRole {
    fn from(v: Role) -> Self {
        match v {
            Role::Admin => Self::Admin,
            Role::Mentor => Self::Mentor,
            Role::Member => Self::Member,
            Role::User => Self::User,
            Role::Guest => Self::Guest,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, sqlx::Type)]
#[sqlx(type_name = "\"Division\"", rename_all = "SCREAMING_SNAKE_CASE")]
pub enum DbDivision {
    Software,
    Embedded,
    Multimedia,
    Networking,
}

impl From<DbDivision> for Division {
    fn from(v: DbDivision) -> Self {
        match v {
            DbDivision::Software => Self::Software,
            DbDivision::Embedded => Self::Embedded,
            DbDivision::Multimedia => Self::Multimedia,
            DbDivision::Networking => Self::Networking,
        }
    }
}

impl From<Division> for DbDivision {
    fn from(v: Division) -> Self {
        match v {
            Division::Software => Self::Software,
            Division::Embedded => Self::Embedded,
            Division::Multimedia => Self::Multimedia,
            Division::Networking => Self::Networking,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, sqlx::Type)]
#[sqlx(type_name = "\"UserStatus\"", rename_all = "SCREAMING_SNAKE_CASE")]
pub enum DbUserStatus {
    Pending,
    Verified,
    Rejected,
    Archived,
}

impl From<DbUserStatus> for UserStatus {
    fn from(v: DbUserStatus) -> Self {
        match v {
            DbUserStatus::Pending => Self::Pending,
            DbUserStatus::Verified => Self::Verified,
            DbUserStatus::Rejected => Self::Rejected,
            DbUserStatus::Archived => Self::Archived,
        }
    }
}

impl From<UserStatus> for DbUserStatus {
    fn from(v: UserStatus) -> Self {
        match v {
            UserStatus::Pending => Self::Pending,
            UserStatus::Verified => Self::Verified,
            UserStatus::Rejected => Self::Rejected,
            UserStatus::Archived => Self::Archived,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, sqlx::Type)]
#[sqlx(type_name = "\"CurriculumStatus\"", rename_all = "SCREAMING_SNAKE_CASE")]
pub enum DbCurriculumStatus {
    Active,
    Archived,
}

impl From<DbCurriculumStatus> for CurriculumStatus {
    fn from(v: DbCurriculumStatus) -> Self {
        match v {
            DbCurriculumStatus::Active => Self::Active,
            DbCurriculumStatus::Archived => Self::Archived,
        }
    }
}

impl From<CurriculumStatus> for DbCurriculumStatus {
    fn from(v: CurriculumStatus) -> Self {
        match v {
            CurriculumStatus::Active => Self::Active,
            CurriculumStatus::Archived => Self::Archived,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, sqlx::Type)]
#[sqlx(type_name = "\"CurriculumCourseType\"", rename_all = "SCREAMING_SNAKE_CASE")]
pub enum DbCurriculumCourseType {
    Core,
    Elective,
}

impl From<DbCurriculumCourseType> for CurriculumCourseType {
    fn from(v: DbCurriculumCourseType) -> Self {
        match v {
            DbCurriculumCourseType::Core => Self::Core,
            DbCurriculumCourseType::Elective => Self::Elective,
        }
    }
}

impl From<CurriculumCourseType> for DbCurriculumCourseType {
    fn from(v: CurriculumCourseType) -> Self {
        match v {
            CurriculumCourseType::Core => Self::Core,
            CurriculumCourseType::Elective => Self::Elective,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, sqlx::Type)]
#[sqlx(type_name = "\"UserCurriculumStatus\"", rename_all = "SCREAMING_SNAKE_CASE")]
pub enum DbUserCurriculumStatus {
    InProgress,
    Completed,
}

impl From<DbUserCurriculumStatus> for UserCurriculumStatus {
    fn from(v: DbUserCurriculumStatus) -> Self {
        match v {
            DbUserCurriculumStatus::InProgress => Self::InProgress,
            DbUserCurriculumStatus::Completed => Self::Completed,
        }
    }
}

impl From<UserCurriculumStatus> for DbUserCurriculumStatus {
    fn from(v: UserCurriculumStatus) -> Self {
        match v {
            UserCurriculumStatus::InProgress => Self::InProgress,
            UserCurriculumStatus::Completed => Self::Completed,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, sqlx::Type)]
#[sqlx(type_name = "\"CourseStatus\"", rename_all = "SCREAMING_SNAKE_CASE")]
pub enum DbCourseStatus {
    Draft,
    Published,
    Archived,
}

impl From<DbCourseStatus> for CourseStatus {
    fn from(v: DbCourseStatus) -> Self {
        match v {
            DbCourseStatus::Draft => Self::Draft,
            DbCourseStatus::Published => Self::Published,
            DbCourseStatus::Archived => Self::Archived,
        }
    }
}

impl From<CourseStatus> for DbCourseStatus {
    fn from(v: CourseStatus) -> Self {
        match v {
            CourseStatus::Draft => Self::Draft,
            CourseStatus::Published => Self::Published,
            CourseStatus::Archived => Self::Archived,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, sqlx::Type)]
#[sqlx(type_name = "\"EnrollmentStatus\"", rename_all = "SCREAMING_SNAKE_CASE")]
pub enum DbEnrollmentStatus {
    Pending,
    Active,
    Cancelled,
}

impl From<DbEnrollmentStatus> for EnrollmentStatus {
    fn from(v: DbEnrollmentStatus) -> Self {
        match v {
            DbEnrollmentStatus::Pending => Self::Pending,
            DbEnrollmentStatus::Active => Self::Active,
            DbEnrollmentStatus::Cancelled => Self::Cancelled,
        }
    }
}

impl From<EnrollmentStatus> for DbEnrollmentStatus {
    fn from(v: EnrollmentStatus) -> Self {
        match v {
            EnrollmentStatus::Pending => Self::Pending,
            EnrollmentStatus::Active => Self::Active,
            EnrollmentStatus::Cancelled => Self::Cancelled,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, sqlx::Type)]
#[sqlx(type_name = "\"SubmissionType\"", rename_all = "SCREAMING_SNAKE_CASE")]
pub enum DbSubmissionType {
    Task,
    Project,
}

impl From<DbSubmissionType> for SubmissionType {
    fn from(v: DbSubmissionType) -> Self {
        match v {
            DbSubmissionType::Task => Self::Task,
            DbSubmissionType::Project => Self::Project,
        }
    }
}

impl From<SubmissionType> for DbSubmissionType {
    fn from(v: SubmissionType) -> Self {
        match v {
            SubmissionType::Task => Self::Task,
            SubmissionType::Project => Self::Project,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, sqlx::Type)]
#[sqlx(type_name = "\"SubmissionStatus\"", rename_all = "SCREAMING_SNAKE_CASE")]
pub enum DbSubmissionStatus {
    Pending,
    Reviewed,
}

impl From<DbSubmissionStatus> for SubmissionStatus {
    fn from(v: DbSubmissionStatus) -> Self {
        match v {
            DbSubmissionStatus::Pending => Self::Pending,
            DbSubmissionStatus::Reviewed => Self::Reviewed,
        }
    }
}

impl From<SubmissionStatus> for DbSubmissionStatus {
    fn from(v: SubmissionStatus) -> Self {
        match v {
            SubmissionStatus::Pending => Self::Pending,
            SubmissionStatus::Reviewed => Self::Reviewed,
        }
    }
}
