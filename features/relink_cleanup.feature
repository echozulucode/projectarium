Feature: Reconnect a project and review cleanup safely
  As a project owner
  I want to reconnect my work and review cleanup at a glance
  So that I can keep the catalog current without risking unique files

  Scenario: Confirm a renamed project
    Given an individual folder has moved
    When I review its old and new locations and confirm the match
    Then the same project appears at its new location after restarting

  Scenario: Decline a proposed relink
    Given a renamed individual project
    When I cancel the location change
    Then the catalog retains its previous location

  Scenario: Refuse a replacement
    Given I reviewed a moved project
    When another folder replaces it before confirmation
    Then the original registration stays unchanged

  Scenario: Review a generated dependency folder
    Given a project contains a verified local dependency folder
    When I review cleanup
    Then the whole eligible folder appears as a single preselected choice
    And I can inspect the evidence before confirming

  Scenario: Preserve a changed tree
    Given I confirmed a dependency folder for quarantine
    When new work appears before it can move
    Then the folder remains in place

  Scenario: Understand missing Git history
    Given a project has no first commit
    When I review cleanup
    Then routine cleanup stays quiet when Git verifies the new repository
    And Git evidence remains available in the details

  Scenario: Check a cleanup result
    Given I confirmed a cleanup
    When the operation finishes
    Then I see a brief outcome and any failures
    And I can inspect the receipt for completed items
