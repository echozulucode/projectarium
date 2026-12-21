Feature: Retire a redundant checkout without losing work
  As a developer comparing copies of a repository
  I want to keep a verified copy and recover the one I retire
  So that I can undo my decision

  Scenario: Review the exact checkout
    Given I have matching independent copies and a complete archive
    When I choose which copy to keep
    Then I see both locations and the recovery destination
    And neither checkout has moved

  Scenario Outline: A matching origin is insufficient
    Given the checkout I want to retire has <risk>
    When I request a removal review
    Then the risk prevents removal

    Examples:
      | risk                              |
      | uncommitted work                  |
      | an ignored local file             |
      | a saved stash                     |
      | history missing from the survivor |
      | a nested keep marker              |
      | a damaged recovery archive        |

  Scenario: A confirmation cannot be reused
    Given I retired one checkout
    When the same confirmation is sent again
    Then nothing else moves

  @wip
  Scenario: Retiring a checkout needs no typed code
    Given I reviewed one checkout for retirement
    When I confirm with a single button
    Then the checkout moves to recovery

  Scenario: An old review is checked again
    Given I reviewed one checkout and left the review open for a long time
    When I confirm
    Then the current evidence is checked before anything moves

  Scenario: A review becomes stale
    Given I reviewed a checkout for quarantine
    When new work appears before confirmation
    Then my confirmation cannot move the checkout

  Scenario: The backup becomes unusable
    Given I reviewed a checkout with a verified full archive
    When the archive is corrupted before I confirm
    Then neither checkout moves

  Scenario: Recover a retired checkout
    Given I explicitly confirmed moving a redundant checkout to quarantine
    When I confirm recovery to the vacant original location
    Then the original checkout is available again
    And the surviving copy is unchanged

  Scenario: A replacement occupies the old location
    Given another project now occupies a retired checkout's location
    When I request recovery
    Then the replacement is untouched
    And the quarantined checkout remains available

  @pa_7_1
  Scenario: Investigate work missing from the keeper
    Given a copy has a local commit missing from my keeper
    When I review removing that copy
    Then I see which copy has unique work and why removal is blocked
    And I can open that project for inspection without leaving the comparison
    And neither copy moves
