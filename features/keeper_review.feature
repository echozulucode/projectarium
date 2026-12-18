Feature: Preserve a preferred checkout while reviewing old projects
  Scenario: Retain a keeper across restarts
    Given two independent checkouts share an origin
    When a developer designates one checkout as the keeper
    Then the designation survives a restart
    And that checkout is blocked from removal

  Scenario: A keeper changes after review
    Given a developer reviewed a redundant checkout for quarantine
    When that checkout becomes the keeper
    Then the previous confirmation cannot move it

  Scenario: An old checkout lacks commit history
    Given a checkout has no commits and no dated source files
    When its folder date predates the inactivity threshold
    Then it appears as an older candidate with limited evidence
    And no human activity is inferred

  Scenario: Check storage after archiving
    Given the original project remains on disk
    When a developer creates a verified archive
    Then the receipt distinguishes ZIP size from recovered disk space

  Scenario: Check storage after cleanup
    Given the project and quarantine share a drive
    When approved files move into local quarantine
    Then the receipt distinguishes moved bytes from freed disk space

  Scenario: Select duplicate projects around a keeper
    Given a developer has designated one of three independent copies as the keeper
    When the developer selects the group
    Then only the two remaining copies are checked
    And no action has been approved

  Scenario: Look for standalone programming projects
    Given a root contains an Eclipse project, Python projects and loose files
    When the developer enables folder discovery and refreshes
    Then the catalog includes the standalone programming projects
    And the loose files do not generate a project

  Scenario: Archive a draft before its first Git commit
    Given a new repository contains untracked source before its first commit
    When the developer confirms a full archive and restores it to a separate location
    Then the restored files match the draft
    And the original remains in place

  @pa_7_2
  Scenario: Know what moving output will do to the drive
    Given 2 GB of verified output is selected for quarantine on the same drive
    When a developer chooses the recoverable option in ordinary cleanup
    Then the review shows 2 GB will move
    And no space is expected back on that drive
    And the destination is visible before confirmation

  @pa_7_2
  Scenario: Check the cost of keeping a ZIP
    Given the archive destination is on the project drive
    When a developer reviews an archive
    Then the review explains that the original stays and the ZIP needs additional space
    And the uncompressed project size is not offered as savings
