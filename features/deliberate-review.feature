Feature: Act on observations deliberately
  As a developer investigating an old checkout
  I want separate cleanup and archive decisions
  So that reviewing a suggestion never changes my work

  Scenario: Inspect an observation
    Given several checkouts may share an origin
    When I follow the notice
    Then I can compare the matching projects
    And none is selected for cleanup

  Scenario: Preserve an edited copy
    Given I have chosen a checkout with local work
    When I review an archive
    Then the retained files include my local changes by default
    And the original remains untouched
    And the archive awaits my explicit decision

  Scenario: Decline cleanup
    Given I have chosen an old project
    When I dismiss the cleanup review
    Then every project file stays in place

  Scenario: Protect newly arrived work
    Given I have confirmed specific files for quarantine
    When the checkout changes before the move
    Then the affected files remain in place
    And I learn that the review is out of date

  Scenario: Preserve a protected copy
    Given a checkout has a keep marker
    When I inspect cleanup options
    Then the protection prevents moving any of its files
